use super::{risk_label, select_leftovers};
use chipacabra_core::leftovers::{Leftover, LeftoverKind, LeftoverRisk};

fn leftover(id: &str, risk: LeftoverRisk) -> Leftover {
    Leftover {
        id: id.to_owned(),
        kind: LeftoverKind::OrphanedApp,
        name: id.to_owned(),
        detail: "detail".to_owned(),
        path: None,
        reason: "reason".to_owned(),
        size_bytes: 10,
        risk,
        detail_message: None,
        reason_message: None,
    }
}

#[test]
fn selection_keeps_safe_defaults_and_unless_explicit() {
    let plan = vec![
        leftover("safe", LeftoverRisk::Safe),
        leftover("review", LeftoverRisk::Review),
        leftover("risky", LeftoverRisk::Risky),
    ];
    assert_eq!(
        select_leftovers(&plan, &[], false, false).expect("empty"),
        Vec::new()
    );
    let safe = select_leftovers(&plan, &[], true, false).expect("safe");
    assert_eq!(safe.len(), 1);
    assert_eq!(safe[0].id, "safe");
    let reviewed = select_leftovers(&plan, &[], true, true).expect("review");
    assert_eq!(reviewed.len(), 2);
    assert!(reviewed.iter().all(|item| item.id != "risky"));
    let explicit =
        select_leftovers(&plan, &["risky".to_owned()], false, false).expect("explicit risky");
    assert_eq!(explicit.len(), 1);
    assert!(select_leftovers(&plan, &["missing".to_owned()], false, false).is_err());
}

#[test]
fn duplicate_ids_are_ignored_and_risk_labels_are_stable() {
    let plan = vec![
        leftover("safe", LeftoverRisk::Safe),
        leftover("safe", LeftoverRisk::Safe),
    ];
    let selected = select_leftovers(&plan, &["safe".to_owned(), "safe".to_owned()], false, false)
        .expect("selected");
    assert_eq!(selected.len(), 1);
    assert_eq!(risk_label(LeftoverRisk::Safe), "safe");
    assert_eq!(risk_label(LeftoverRisk::Review), "review");
    assert_eq!(risk_label(LeftoverRisk::Risky), "risky");
}
