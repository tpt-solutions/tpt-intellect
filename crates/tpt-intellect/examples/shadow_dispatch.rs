//! Shadow-mode replay for technician assignment (spec §5; docs/SHADOW_MODE.md).
//!
//! Replays logged jobs. For each job, the library proposes the technician it would have
//! chosen, and that is compared with the dispatcher's real choice. Nothing is assigned: this
//! only measures agreement, and how well the top pick's confidence matches how often it agrees.
//!
//! Input: a CSV file with one row per (job, candidate technician):
//!
//! ```text
//! job_id,technician_id,skill_match,distance_km,load,chosen,outcome
//! ```
//!
//! * `skill_match` in [0, 1]; `distance_km` ≥ 0; `load` in [0, 1] (current workload).
//! * `chosen` is `1` on exactly one row per job (the dispatcher's pick), otherwise `0`.
//! * `outcome` is the job's result in [0, 1], filled on the chosen row (blank is allowed).
//!
//! Without a path, the example runs on a **synthetic** dataset generated here. The synthetic
//! numbers show that the harness works. They say nothing about any real dispatcher.
//!
//! `cargo run -p tpt-intellect --example shadow_dispatch -- path/to/jobs.csv`

#![allow(missing_docs)]

use std::collections::BTreeMap;
use std::error::Error;

use tpt_intellect_ensemble::expected_calibration_error;

/// One candidate technician for one job.
#[derive(Debug, Clone, PartialEq)]
struct Candidate {
    technician_id: String,
    skill_match: f64,
    distance_km: f64,
    load: f64,
}

/// One logged job: its candidates, the dispatcher's choice and the observed outcome.
#[derive(Debug, Clone, PartialEq)]
struct Job {
    job_id: String,
    candidates: Vec<Candidate>,
    chosen: usize,
    outcome: Option<f64>,
}

/// The rule the library proposes. It is a placeholder for a real model. Higher is better.
fn score(candidate: &Candidate) -> f64 {
    3.0 * candidate.skill_match - 0.05 * candidate.distance_km - 2.0 * candidate.load
}

/// Softmax over candidate scores, so each candidate gets a probability.
fn softmax(scores: &[f64]) -> Vec<f64> {
    let max = scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let exps: Vec<f64> = scores.iter().map(|s| (s - max).exp()).collect();
    let total: f64 = exps.iter().sum();
    exps.into_iter().map(|e| e / total).collect()
}

#[derive(Debug, Default)]
struct Report {
    jobs: usize,
    agreements: usize,
    outcome_when_agreed: Vec<f64>,
    outcome_when_disagreed: Vec<f64>,
    calibration: Vec<(f64, bool)>,
}

fn evaluate(jobs: &[Job]) -> Report {
    let mut report = Report::default();
    for job in jobs {
        let scores: Vec<f64> = job.candidates.iter().map(score).collect();
        let probabilities = softmax(&scores);
        let (top, top_probability) = probabilities
            .iter()
            .copied()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
            .expect("a job has at least one candidate");
        let agreed = top == job.chosen;

        report.jobs += 1;
        report.agreements += usize::from(agreed);
        report.calibration.push((top_probability, agreed));
        if let Some(outcome) = job.outcome {
            if agreed {
                report.outcome_when_agreed.push(outcome);
            } else {
                report.outcome_when_disagreed.push(outcome);
            }
        }
    }
    report
}

fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

fn print_report(report: &Report, source: &str) {
    println!("Source: {source}");
    println!("Jobs replayed: {}", report.jobs);
    let agreement = report.agreements as f64 / report.jobs.max(1) as f64;
    println!("Agreement with dispatcher: {:.1}%", agreement * 100.0);
    let ece = expected_calibration_error(&report.calibration, 10);
    println!("Calibration (ECE, 10 bins): {ece:.3}");
    match mean(&report.outcome_when_agreed) {
        Some(m) => println!(
            "Mean outcome when library agreed:    {m:.3} (n={})",
            report.outcome_when_agreed.len()
        ),
        None => println!("Mean outcome when library agreed:    no outcomes recorded"),
    }
    match mean(&report.outcome_when_disagreed) {
        Some(m) => println!(
            "Mean outcome when library disagreed: {m:.3} (n={})",
            report.outcome_when_disagreed.len()
        ),
        None => println!("Mean outcome when library disagreed: no outcomes recorded"),
    }
    println!();
    println!(
        "Note: outcomes exist only for the dispatcher's own choices. The disagreement column is \
         observational, not a counterfactual estimate of what the library's pick would have achieved."
    );
}

/// Parses the CSV described in the module docs. Fields are plain (no quoting).
fn parse_csv(text: &str) -> Result<Vec<Job>, Box<dyn Error>> {
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let header = lines.next().ok_or("empty file")?;
    if header.trim() != "job_id,technician_id,skill_match,distance_km,load,chosen,outcome" {
        return Err(format!("unexpected header: {header}").into());
    }

    let mut order: Vec<String> = Vec::new();
    let mut grouped: BTreeMap<String, Job> = BTreeMap::new();
    let mut chosen_rows: BTreeMap<String, usize> = BTreeMap::new();
    for (line_number, line) in lines.enumerate() {
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        if fields.len() != 7 {
            return Err(format!("line {}: expected 7 fields", line_number + 2).into());
        }
        let number = |index: usize| -> Result<f64, Box<dyn Error>> {
            fields[index].parse::<f64>().map_err(|_| {
                format!(
                    "line {}: bad number in field {}",
                    line_number + 2,
                    index + 1
                )
                .into()
            })
        };
        let candidate = Candidate {
            technician_id: fields[1].to_owned(),
            skill_match: number(2)?,
            distance_km: number(3)?,
            load: number(4)?,
        };
        if !(0.0..=1.0).contains(&candidate.skill_match) || !(0.0..=1.0).contains(&candidate.load) {
            return Err(format!(
                "line {}: skill_match and load must be in [0, 1]",
                line_number + 2
            )
            .into());
        }
        let chosen = fields[5] == "1";
        let outcome = if fields[6].is_empty() {
            None
        } else {
            Some(number(6)?)
        };

        let job_id = fields[0].to_owned();
        if !grouped.contains_key(&job_id) {
            order.push(job_id.clone());
            grouped.insert(
                job_id.clone(),
                Job {
                    job_id: job_id.clone(),
                    candidates: Vec::new(),
                    chosen: 0,
                    outcome: None,
                },
            );
        }
        let job = grouped.get_mut(&job_id).expect("inserted above");
        if chosen {
            job.chosen = job.candidates.len();
            job.outcome = outcome;
            *chosen_rows.entry(job_id.clone()).or_insert(0) += 1;
        }
        job.candidates.push(candidate);
    }

    let mut jobs = Vec::with_capacity(order.len());
    for job_id in order {
        let job = grouped.remove(&job_id).expect("recorded above");
        match chosen_rows.get(&job.job_id).copied().unwrap_or(0) {
            1 => jobs.push(job),
            0 => return Err(format!("job {}: no row marked chosen", job.job_id).into()),
            n => {
                return Err(
                    format!("job {}: {n} rows marked chosen, expected 1", job.job_id).into(),
                );
            }
        }
    }
    Ok(jobs)
}

/// Deterministic synthetic jobs. The dispatcher follows the same rule as the library, plus
/// noise, so the agreement figure is illustrative only.
fn synthetic_jobs(count: usize) -> Vec<Job> {
    let mut state: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    (0..count)
        .map(|j| {
            let candidates: Vec<Candidate> = (0..4)
                .map(|t| Candidate {
                    technician_id: format!("T{t}"),
                    skill_match: next(),
                    distance_km: next() * 50.0,
                    load: next(),
                })
                .collect();
            let noisy: Vec<f64> = candidates
                .iter()
                .map(|c| score(c) + (next() - 0.5) * 1.2)
                .collect();
            let chosen = noisy
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map(|(i, _)| i)
                .expect("four candidates");
            let outcome = 0.4 + 0.6 * candidates[chosen].skill_match + 0.1 * (next() - 0.5);
            Job {
                job_id: format!("SYN-{j:04}"),
                candidates,
                chosen,
                outcome: Some(outcome.clamp(0.0, 1.0)),
            }
        })
        .collect()
}

fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args().nth(1) {
        Some(path) => {
            let text = std::fs::read_to_string(&path)?;
            let jobs = parse_csv(&text)?;
            print_report(&evaluate(&jobs), &path);
        }
        None => {
            let jobs = synthetic_jobs(500);
            print_report(&evaluate(&jobs), "SYNTHETIC data generated by this example");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "job_id,technician_id,skill_match,distance_km,load,chosen,outcome\n\
        J1,A,0.9,5,0.1,0,\n\
        J1,B,0.2,40,0.9,1,0.7\n\
        J2,A,0.8,10,0.2,1,0.9\n\
        J2,B,0.1,2,0.1,0,\n";

    #[test]
    fn parses_jobs_and_chosen_candidates() {
        let jobs = parse_csv(SAMPLE).unwrap();
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].job_id, "J1");
        assert_eq!(jobs[0].chosen, 1);
        assert_eq!(jobs[0].outcome, Some(0.7));
        assert_eq!(jobs[1].outcome, Some(0.9));
    }

    #[test]
    fn rejects_a_job_with_no_chosen_row() {
        let bad = "job_id,technician_id,skill_match,distance_km,load,chosen,outcome\n\
            J1,A,0.9,5,0.1,0,\n\
            J1,B,0.2,40,0.9,0,\n";
        let error = parse_csv(bad).unwrap_err().to_string();
        assert!(error.contains("no row marked chosen"), "{error}");
    }

    #[test]
    fn rejects_a_job_with_two_chosen_rows() {
        let bad = "job_id,technician_id,skill_match,distance_km,load,chosen,outcome\n\
            J1,A,0.9,5,0.1,1,0.5\n\
            J1,B,0.2,40,0.9,1,0.5\n";
        let error = parse_csv(bad).unwrap_err().to_string();
        assert!(error.contains("expected 1"), "{error}");
    }

    #[test]
    fn rejects_bad_header_and_out_of_range_values() {
        assert!(parse_csv("wrong,header\n").is_err());
        let bad = "job_id,technician_id,skill_match,distance_km,load,chosen,outcome\n\
            J1,A,1.5,5,0.1,1,0.5\n";
        assert!(parse_csv(bad).is_err());
    }

    #[test]
    fn library_pick_agrees_when_dispatcher_follows_the_rule() {
        // J1: A (skill 0.9, near, idle) scores highest; the dispatcher chose B, so disagree.
        // J2: A is the best by the rule and was chosen, so agree.
        let report = evaluate(&parse_csv(SAMPLE).unwrap());
        assert_eq!(report.jobs, 2);
        assert_eq!(report.agreements, 1);
        assert_eq!(report.outcome_when_agreed, vec![0.9]);
        assert_eq!(report.outcome_when_disagreed, vec![0.7]);
    }

    #[test]
    fn synthetic_run_produces_a_plausible_agreement_rate() {
        let report = evaluate(&synthetic_jobs(500));
        let agreement = report.agreements as f64 / report.jobs as f64;
        assert!(agreement > 0.5 && agreement < 1.0, "agreement {agreement}");
    }
}
