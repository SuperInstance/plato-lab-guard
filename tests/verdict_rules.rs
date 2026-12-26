use plato_lab_guard::*;

fn hyp(id: &str, claim: &str, t: f32) -> Hypothesis {
    Hypothesis::new(id, claim, t).with_conditions(vec!["10K iterations".to_string()])
}

fn run(id: &str, x: f32) -> ExperimentResult {
    ExperimentResult {
        hypothesis_id: id.to_string(),
        comprehension: x,
        generalization: x,
        retention: x,
        raw_accuracy: 0.5,
        details: String::new(),
    }
}

#[test]
fn a_hypothesis_that_failed_the_gates_gets_no_verdict() {
    let mut g = LabGuard::new();
    g.submit(Hypothesis::new("a", "x always works", 0.5));
    assert!(g.evaluate(&run("a", 1.0)).is_none());
    assert_eq!(g.hypothesis("a").unwrap().status, HypothesisStatus::Pending);
}

#[test]
fn a_rejected_hypothesis_can_be_fixed_and_resubmitted() {
    let mut g = LabGuard::new();
    g.submit(Hypothesis::new("a", "Snapping lowers drift", 0.5));
    assert_eq!(
        g.submit(hyp("a", "Snapping lowers drift", 0.5)),
        GateResult::Pass
    );
}

#[test]
fn an_accepted_hypothesis_is_not_overwritten() {
    let mut g = LabGuard::new();
    g.submit(hyp("a", "Snapping lowers drift", 0.1));
    assert!(g.submit(hyp("a", "Snapping lowers drift", 0.99)) != GateResult::Pass);
    let kept = g.hypothesis("a").unwrap();
    assert_eq!(
        (kept.threshold, kept.status),
        (0.1, HypothesisStatus::Gated)
    );
}

#[test]
fn one_verdict_per_registration() {
    let mut g = LabGuard::new();
    g.submit(hyp("a", "Snapping lowers drift", 0.5));
    assert!(!g.evaluate(&run("a", 0.1)).unwrap().passed);
    assert!(g.evaluate(&run("a", 1.0)).is_none());
    assert_eq!(g.total_evaluated(), 1);
}

#[test]
fn scores_outside_the_range_get_no_verdict() {
    let mut g = LabGuard::new();
    g.submit(hyp("a", "Snapping lowers drift", 0.5));
    for bad in [2.0, -1.0, f32::NAN, f32::INFINITY] {
        assert!(run("a", bad).achievement_loss().is_nan(), "{bad}");
        assert!(g.evaluate(&run("a", bad)).is_none());
    }
    assert!(g.evaluate(&run("a", 1.0)).is_some());
}

#[test]
fn gates_see_through_punctuation_blank_conditions_and_nan() {
    let mut g = LabGuard::new();
    for (id, h) in [
        ("p", hyp("p", "This works, always.", 0.5)),
        ("n", hyp("n", "Snapping lowers drift", f32::NAN)),
        (
            "b",
            Hypothesis::new("b", "Snapping lowers drift", 0.5).with_conditions(vec!["  ".into()]),
        ),
    ] {
        assert!(g.submit(h) != GateResult::Pass, "{id}");
    }
}

#[test]
fn an_empty_lab_has_no_average() {
    assert!(LabGuard::new().average_loss().is_nan());
}
