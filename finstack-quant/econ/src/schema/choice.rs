pub(super) fn choice() -> crate::ChoiceSpec {
    crate::ChoiceSpec {
        model: crate::ChoiceModel::BinaryLogit,
        names: vec![],
        categories: vec!["no".into(), "yes".into()],
        x: vec![vec![]; 4],
        y: vec![0, 1, 1, 1],
        effects: crate::ChoiceEffects::Average,
        threshold: None,
        brant: false,
        omit: None,
    }
}
