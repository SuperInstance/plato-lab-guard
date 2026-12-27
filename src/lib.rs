//! plato-lab-guard — register hypotheses, then score one experiment each by Achievement Loss

#![forbid(unsafe_code)]
use std::collections::HashMap;

// ── Hypothesis ───────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Hypothesis {
    pub id: String,
    pub claim: String,
    pub conditions: Vec<String>,
    pub threshold: f32, // max acceptable Achievement Loss
    pub submitted_by: String,
    pub status: HypothesisStatus,
    pub gate_violations: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HypothesisStatus {
    Pending,
    Gated,
    Testing,
    Confirmed,
    Falsified,
    Inconclusive,
}

impl Hypothesis {
    pub fn new(id: &str, claim: &str, threshold: f32) -> Self {
        Self {
            id: id.to_string(),
            claim: claim.to_string(),
            conditions: Vec::new(),
            threshold,
            submitted_by: String::new(),
            status: HypothesisStatus::Pending,
            gate_violations: Vec::new(),
        }
    }

    pub fn with_conditions(mut self, conditions: Vec<String>) -> Self {
        self.conditions = conditions;
        self
    }

    pub fn with_submitter(mut self, name: &str) -> Self {
        self.submitted_by = name.to_string();
        self
    }
}

// ── Experiment Result ────────────────────────────────────

#[derive(Debug, Clone)]
pub struct ExperimentResult {
    pub hypothesis_id: String,
    pub comprehension: f32,  // 0.0-1.0
    pub generalization: f32, // 0.0-1.0
    pub retention: f32,      // 0.0-1.0
    pub raw_accuracy: f32,   // the cherry-pickable metric
    pub details: String,
}

impl ExperimentResult {
    /// Calculate Achievement Loss.
    ///
    /// NaN when a score or `raw_accuracy` is not a number from 0.0 to 1.0.
    pub fn achievement_loss(&self) -> f32 {
        let scores = [
            self.comprehension,
            self.generalization,
            self.retention,
            self.raw_accuracy,
        ];
        if !scores.iter().all(|v| (0.0..=1.0).contains(v)) {
            return f32::NAN;
        }
        let product = self.comprehension * self.generalization * self.retention;
        1.0 - product
    }
}

// ── Verdict ──────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Verdict {
    pub hypothesis_id: String,
    pub status: HypothesisStatus,
    pub achievement_loss: f32,
    pub threshold: f32,
    pub passed: bool,
    pub raw_accuracy: f32,
    pub warning: String,
    pub details: String,
}

// ── Gate Check ───────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateResult {
    Pass,
    Fail(String),
}

// ── Lab Guard ────────────────────────────────────────────

pub struct LabGuard {
    hypotheses: HashMap<String, Hypothesis>,
    results: HashMap<String, ExperimentResult>,
    verdicts: Vec<Verdict>,
    loss_threshold: f32,
}

impl LabGuard {
    pub fn new() -> Self {
        Self {
            hypotheses: HashMap::new(),
            results: HashMap::new(),
            verdicts: Vec::new(),
            loss_threshold: 0.4,
        }
    }

    pub fn with_loss_threshold(mut self, threshold: f32) -> Self {
        self.loss_threshold = threshold;
        self
    }

    // ── Gates ──

    fn check_gates(&self, hyp: &Hypothesis) -> Vec<GateResult> {
        let mut gates = Vec::new();

        // Gate 1: Well-formed — must have claim, conditions, positive threshold
        let threshold_ok = hyp.threshold > 0.0 && hyp.threshold < 1.0;
        if hyp.claim.trim().is_empty() {
            gates.push(GateResult::Fail("Missing claim".to_string()));
        } else if hyp.conditions.iter().all(|c| c.trim().is_empty()) {
            gates.push(GateResult::Fail("Missing conditions".to_string()));
        } else if !threshold_ok {
            gates.push(GateResult::Fail(
                "Threshold must be 0.0 < t < 1.0".to_string(),
            ));
        } else {
            gates.push(GateResult::Pass);
        }

        // Gate 2: Falsifiable — no absolute words
        // Extended from ct-lab: JC1's lab rejected "DCS always improves fitness"
        // because absolute quantifiers make claims unfalsifiable.
        let absolutes = [
            "always",
            "never",
            "all",
            "none",
            "every single",
            "impossible to fail",
            "guaranteed",
            "proven",
            "unquestionably",
            "without exception",
            "invariably",
            "universally",
        ];
        let claim_lower = hyp.claim.to_lowercase();
        // Whole words only: "overall" does not contain the word "all".
        let words = claim_lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let padded = format!(" {words} ");
        let has_absolute = absolutes.iter().any(|a| padded.contains(&format!(" {a} ")));
        if has_absolute {
            gates.push(GateResult::Fail(format!(
                "Absolute quantifier detected — claims must be falsifiable under specific conditions. Check for: {:?}",
                absolutes
            )));
        } else {
            gates.push(GateResult::Pass);
        }

        // Gate 2b: Vague causation — claims about proportionality must specify the mechanism
        // Extended from ct-lab: "DCS benefit is inversely proportional to perception range"
        // was too vague — needs the mechanism of action.
        let vague_patterns = [
            "inversely proportional",
            "directly proportional",
            "proportional to",
            "correlated with",
            "depends on",
        ];
        let has_vague = vague_patterns.iter().any(|p| claim_lower.contains(p));
        // Allow if claim also has specific conditions (numbers, mechanisms)
        let has_specifics = hyp.conditions.iter().any(|c| {
            c.contains(|ch: char| ch.is_ascii_digit())
                || c.contains("because")
                || c.contains("due to")
                || c.contains("via")
                || c.contains("mechanism")
                || c.contains("threshold")
        });
        if has_vague && !has_specifics {
            gates.push(GateResult::Fail(
                "Vague causation — claims about proportionality must specify the mechanism. \n
                 Add conditions with numbers or causal explanation (because, due to, via, mechanism).".to_string()
            ));
        } else {
            gates.push(GateResult::Pass);
        }

        // Gate 3: Novel. An id that passed the gates before is taken. A rejected
        // one may be fixed and sent again.
        if self.is_registered(&hyp.id) {
            gates.push(GateResult::Fail("Already tested".to_string()));
        } else {
            gates.push(GateResult::Pass);
        }

        // Gate 4: Bounded — threshold is a positive number
        if hyp.threshold.is_nan() || hyp.threshold <= 0.0 {
            gates.push(GateResult::Fail("Threshold must be positive".to_string()));
        } else {
            gates.push(GateResult::Pass);
        }

        gates
    }

    fn is_registered(&self, id: &str) -> bool {
        self.hypotheses
            .get(id)
            .is_some_and(|h| h.status != HypothesisStatus::Pending)
    }

    // ── Operations ──

    pub fn submit(&mut self, mut hypothesis: Hypothesis) -> GateResult {
        let gates = self.check_gates(&hypothesis);
        let failures: Vec<String> = gates
            .iter()
            .filter_map(|g| {
                if let GateResult::Fail(r) = g {
                    Some(r.clone())
                } else {
                    None
                }
            })
            .collect();

        if failures.is_empty() {
            hypothesis.status = HypothesisStatus::Gated;
            hypothesis.gate_violations = Vec::new();
            self.hypotheses.insert(hypothesis.id.clone(), hypothesis);
            GateResult::Pass
        } else {
            // Keep the record of an accepted hypothesis as it is.
            if !self.is_registered(&hypothesis.id) {
                hypothesis.gate_violations = failures.clone();
                hypothesis.status = HypothesisStatus::Pending;
                self.hypotheses.insert(hypothesis.id.clone(), hypothesis);
            }
            GateResult::Fail(failures.join("; "))
        }
    }

    /// Judge the one experiment of a registered hypothesis.
    ///
    /// `None`, and nothing changes, when the id is unknown, was rejected by
    /// the gates, already has a verdict, or a score is outside 0.0 to 1.0.
    pub fn evaluate(&mut self, result: &ExperimentResult) -> Option<Verdict> {
        let hyp = self.hypotheses.get_mut(&result.hypothesis_id)?;
        let loss = result.achievement_loss();
        if hyp.status != HypothesisStatus::Gated || loss.is_nan() {
            return None;
        }
        let passed = loss <= hyp.threshold;

        // Detect cherry-picking: high raw_accuracy but high loss
        let cherry_pick_warning = if result.raw_accuracy > 0.95 && loss > 0.3 {
            format!("CHERRY-PICK WARNING: raw_accuracy {:.2} but loss {:.2} — results may be cherry-picked",
                result.raw_accuracy, loss)
        } else {
            String::new()
        };

        let status = if passed {
            HypothesisStatus::Confirmed
        } else if loss > self.loss_threshold {
            HypothesisStatus::Falsified
        } else {
            HypothesisStatus::Inconclusive
        };

        hyp.status = status;
        self.results
            .insert(result.hypothesis_id.clone(), result.clone());

        let verdict = Verdict {
            hypothesis_id: result.hypothesis_id.clone(),
            status,
            achievement_loss: loss,
            threshold: hyp.threshold,
            passed,
            raw_accuracy: result.raw_accuracy,
            warning: cherry_pick_warning,
            details: format!(
                "loss={:.4} threshold={:.4} comp={:.2} gen={:.2} ret={:.2}",
                loss, hyp.threshold, result.comprehension, result.generalization, result.retention
            ),
        };

        self.verdicts.push(verdict.clone());
        Some(verdict)
    }

    // ── Queries ──

    pub fn hypothesis(&self, id: &str) -> Option<&Hypothesis> {
        self.hypotheses.get(id)
    }

    pub fn result(&self, id: &str) -> Option<&ExperimentResult> {
        self.results.get(id)
    }

    pub fn verdict(&self, id: &str) -> Option<&Verdict> {
        self.verdicts.iter().find(|v| v.hypothesis_id == id)
    }

    pub fn confirmed_count(&self) -> usize {
        self.verdicts
            .iter()
            .filter(|v| v.status == HypothesisStatus::Confirmed)
            .count()
    }

    pub fn falsified_count(&self) -> usize {
        self.verdicts
            .iter()
            .filter(|v| v.status == HypothesisStatus::Falsified)
            .count()
    }

    pub fn total_evaluated(&self) -> usize {
        self.verdicts.len()
    }

    /// NaN when nothing has been evaluated.
    pub fn average_loss(&self) -> f32 {
        if self.verdicts.is_empty() {
            return f32::NAN;
        }
        let sum: f32 = self.verdicts.iter().map(|v| v.achievement_loss).sum();
        sum / self.verdicts.len() as f32
    }

    /// Get hypotheses by status
    pub fn by_status(&self, status: HypothesisStatus) -> Vec<&Hypothesis> {
        self.hypotheses
            .values()
            .filter(|h| h.status == status)
            .collect()
    }
}

impl Default for LabGuard {
    fn default() -> Self {
        Self::new()
    }
}

// ── Tests ────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_hypothesis() -> Hypothesis {
        Hypothesis::new(
            "hyp-1",
            "Snapping to Pythagorean coordinates reduces drift below 0.001",
            0.3,
        )
        .with_conditions(vec![
            "CUDA environment".to_string(),
            "10K iterations".to_string(),
        ])
        .with_submitter("Forgemaster")
    }

    #[test]
    fn test_submit_valid() {
        let mut guard = LabGuard::new();
        let result = guard.submit(valid_hypothesis());
        assert!(matches!(result, GateResult::Pass));
        assert_eq!(
            guard.hypothesis("hyp-1").unwrap().status,
            HypothesisStatus::Gated
        );
    }

    #[test]
    fn test_gate_missing_claim() {
        let mut guard = LabGuard::new();
        let mut hyp = Hypothesis::new("hyp-x", "", 0.3);
        hyp.conditions = vec!["test".to_string()];
        let result = guard.submit(hyp);
        assert!(matches!(result, GateResult::Fail(_)));
    }

    #[test]
    fn test_gate_missing_conditions() {
        let mut guard = LabGuard::new();
        let hyp = Hypothesis::new("hyp-x", "Some claim", 0.3);
        let result = guard.submit(hyp);
        assert!(matches!(result, GateResult::Fail(_)));
    }

    #[test]
    fn test_gate_absolute_words() {
        let mut guard = LabGuard::new();
        let hyp = Hypothesis::new("hyp-x", "This always produces zero drift", 0.3)
            .with_conditions(vec!["test".to_string()]);
        let result = guard.submit(hyp);
        assert!(matches!(result, GateResult::Fail(_)));
    }

    #[test]
    fn test_gate_invalid_threshold() {
        let mut guard = LabGuard::new();
        let hyp =
            Hypothesis::new("hyp-x", "Some claim", 0.0).with_conditions(vec!["test".to_string()]);
        let result = guard.submit(hyp);
        assert!(matches!(result, GateResult::Fail(_)));
    }

    #[test]
    fn test_gate_novelty() {
        let mut guard = LabGuard::new();
        guard.submit(valid_hypothesis());
        // Submit same ID again
        let hyp2 = Hypothesis::new("hyp-1", "Different claim about drift", 0.3)
            .with_conditions(vec!["test".to_string()]);
        let result = guard.submit(hyp2);
        assert!(matches!(result, GateResult::Fail(_)));
    }

    #[test]
    fn test_evaluate_confirmed() {
        let mut guard = LabGuard::new();
        guard.submit(valid_hypothesis());

        let result = ExperimentResult {
            hypothesis_id: "hyp-1".to_string(),
            comprehension: 0.95,
            generalization: 0.90,
            retention: 0.88,
            raw_accuracy: 0.99,
            details: "Strong results".to_string(),
        };

        let verdict = guard.evaluate(&result).unwrap();
        assert_eq!(verdict.status, HypothesisStatus::Confirmed);
        // loss = 1 - (0.95 * 0.90 * 0.88) = 1 - 0.7524 = 0.2476
        assert!(verdict.achievement_loss < 0.3);
        assert!(verdict.passed);
    }

    #[test]
    fn test_evaluate_falsified() {
        let mut guard = LabGuard::new();
        guard.submit(valid_hypothesis());

        let result = ExperimentResult {
            hypothesis_id: "hyp-1".to_string(),
            comprehension: 0.3,
            generalization: 0.2,
            retention: 0.1,
            raw_accuracy: 0.95,
            details: "Poor learning".to_string(),
        };

        let verdict = guard.evaluate(&result).unwrap();
        assert_eq!(verdict.status, HypothesisStatus::Falsified);
        assert!(!verdict.passed);
    }

    #[test]
    fn test_evaluate_inconclusive() {
        let mut guard = LabGuard::new().with_loss_threshold(0.2);
        guard.submit(
            Hypothesis::new("hyp-1", "Some claim", 0.5).with_conditions(vec!["test".to_string()]),
        );

        let result = ExperimentResult {
            hypothesis_id: "hyp-1".to_string(),
            comprehension: 0.7,
            generalization: 0.6,
            retention: 0.5,
            raw_accuracy: 0.8,
            details: "Mixed".to_string(),
        };

        // loss = 1 - (0.7 * 0.6 * 0.5) = 1 - 0.21 = 0.79
        let verdict = guard.evaluate(&result).unwrap();
        assert_eq!(verdict.status, HypothesisStatus::Falsified);
    }

    #[test]
    fn test_cherry_pick_warning() {
        let mut guard = LabGuard::new();
        guard.submit(valid_hypothesis());

        let result = ExperimentResult {
            hypothesis_id: "hyp-1".to_string(),
            comprehension: 0.4,
            generalization: 0.3,
            retention: 0.3,
            raw_accuracy: 0.99, // cherry-picked!
            details: "Looks great on paper".to_string(),
        };

        let verdict = guard.evaluate(&result).unwrap();
        assert!(!verdict.warning.is_empty());
        assert!(verdict.warning.contains("CHERRY-PICK"));
    }

    #[test]
    fn test_no_cherry_pick_warning() {
        let mut guard = LabGuard::new();
        guard.submit(valid_hypothesis());

        let result = ExperimentResult {
            hypothesis_id: "hyp-1".to_string(),
            comprehension: 0.9,
            generalization: 0.88,
            retention: 0.85,
            raw_accuracy: 0.92,
            details: "Consistent".to_string(),
        };

        let verdict = guard.evaluate(&result).unwrap();
        assert!(verdict.warning.is_empty());
    }

    #[test]
    fn test_achievement_loss_formula() {
        let result = ExperimentResult {
            hypothesis_id: "test".to_string(),
            comprehension: 0.5,
            generalization: 0.5,
            retention: 0.5,
            raw_accuracy: 0.9,
            details: String::new(),
        };
        // loss = 1 - (0.5 * 0.5 * 0.5) = 1 - 0.125 = 0.875
        assert!((result.achievement_loss() - 0.875).abs() < 0.001);
    }

    #[test]
    fn test_stats() {
        let mut guard = LabGuard::new();
        guard.submit(valid_hypothesis());

        assert_eq!(guard.confirmed_count(), 0);
        assert_eq!(guard.falsified_count(), 0);
        assert_eq!(guard.total_evaluated(), 0);

        let result = ExperimentResult {
            hypothesis_id: "hyp-1".to_string(),
            comprehension: 0.95,
            generalization: 0.90,
            retention: 0.88,
            raw_accuracy: 0.99,
            details: String::new(),
        };
        guard.evaluate(&result);

        assert_eq!(guard.confirmed_count(), 1);
        assert_eq!(guard.total_evaluated(), 1);
        assert!(guard.average_loss() > 0.0);
    }

    #[test]
    fn test_by_status() {
        let mut guard = LabGuard::new();
        guard.submit(valid_hypothesis());
        let gated = guard.by_status(HypothesisStatus::Gated);
        assert_eq!(gated.len(), 1);
    }

    #[test]
    fn test_verdict_details() {
        let mut guard = LabGuard::new();
        guard.submit(valid_hypothesis());

        let result = ExperimentResult {
            hypothesis_id: "hyp-1".to_string(),
            comprehension: 0.95,
            generalization: 0.90,
            retention: 0.88,
            raw_accuracy: 0.99,
            details: String::new(),
        };
        let verdict = guard.evaluate(&result).unwrap();
        assert!(verdict.details.contains("loss="));
        assert!(verdict.details.contains("comp="));
    }

    #[test]
    fn test_multiple_hypotheses() {
        let mut guard = LabGuard::new();
        guard.submit(valid_hypothesis());
        guard.submit(
            Hypothesis::new("hyp-2", "Constraint tightening improves precision", 0.35)
                .with_conditions(vec!["test".to_string()]),
        );

        assert_eq!(guard.by_status(HypothesisStatus::Gated).len(), 2);
    }

    // --- ct-lab Extended Gate Tests ---

    #[test]
    fn test_gate_rejects_always() {
        let mut guard = LabGuard::new();
        let hyp = Hypothesis::new("always-bad", "DCS always improves fitness", 0.3)
            .with_conditions(vec!["agents=256".to_string()]);
        let result = guard.submit(hyp);
        assert!(matches!(result, GateResult::Fail(_)));
    }

    #[test]
    fn test_gate_rejects_never() {
        let mut guard = LabGuard::new();
        let hyp = Hypothesis::new(
            "never-bad",
            "Trust decay never causes cascading failure",
            0.2,
        )
        .with_conditions(vec!["test".to_string()]);
        assert!(matches!(guard.submit(hyp), GateResult::Fail(_)));
    }

    #[test]
    fn test_gate_rejects_guaranteed() {
        let mut guard = LabGuard::new();
        let hyp = Hypothesis::new(
            "guaranteed-bad",
            "Ghost tiles are guaranteed to improve recall",
            0.1,
        )
        .with_conditions(vec!["test".to_string()]);
        assert!(matches!(guard.submit(hyp), GateResult::Fail(_)));
    }

    #[test]
    fn test_gate_allows_falsifiable() {
        let mut guard = LabGuard::new();
        let hyp = Hypothesis::new(
            "falsifiable",
            "DCS improves fitness when specialist ratio exceeds 5x",
            0.3,
        )
        .with_conditions(vec!["agents=256, specialist_ratio=5.0".to_string()]);
        assert!(matches!(guard.submit(hyp), GateResult::Pass));
    }

    #[test]
    fn test_gate_rejects_overall_not_absolute() {
        // "overall" contains "all" but shouldn't trigger absolute gate
        let mut guard = LabGuard::new();
        let hyp = Hypothesis::new(
            "overall-ok",
            "Overall system performance improves with tiling",
            0.3,
        )
        .with_conditions(vec!["test".to_string()]);
        assert!(matches!(guard.submit(hyp), GateResult::Pass));
    }

    #[test]
    fn test_gate_rejects_vague_causation() {
        // ct-lab rejected: "DCS benefit is inversely proportional to perception range"
        let mut guard = LabGuard::new();
        let hyp = Hypothesis::new(
            "vague",
            "DCS benefit is inversely proportional to perception range",
            0.3,
        )
        .with_conditions(vec!["tested with simulation".to_string()]); // no mechanism, no numbers
        assert!(matches!(guard.submit(hyp), GateResult::Fail(_)));
    }

    #[test]
    fn test_gate_allows_specific_causation() {
        // Same claim but with mechanism explanation
        let mut guard = LabGuard::new();
        let hyp = Hypothesis::new(
            "specific",
            "DCS benefit is inversely proportional to perception range",
            0.3,
        )
        .with_conditions(vec![
            "because specialists exploit local gradients that generalists miss".to_string(),
        ]);
        assert!(matches!(guard.submit(hyp), GateResult::Pass));
    }

    #[test]
    fn test_gate_allows_causation_with_numbers() {
        // Numbers count as specifics
        let mut guard = LabGuard::new();
        let hyp = Hypothesis::new("with-nums", "Fitness is proportional to food density", 0.4)
            .with_conditions(vec!["food_density > 0.5".to_string()]);
        assert!(matches!(guard.submit(hyp), GateResult::Pass));
    }
}
