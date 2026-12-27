// Compile-verified copy of the CONTRACT.md example.
fn main() {
    use plato_lab_guard::{ExperimentResult, GateResult, Hypothesis, LabGuard};
    let mut guard = LabGuard::new();
    let hyp = Hypothesis::new("h1", "drift < 0.001", 0.3).with_conditions(vec!["10K iters".into()]);
    assert!(matches!(guard.submit(hyp), GateResult::Pass));
}
