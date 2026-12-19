use gitluneo::{
    i18n::Language::{self, English, French},
    model::Settings,
    ops::{Action, valid_branch},
};

#[test]
fn profiles_keep_their_choice_across_upgrades() {
    let fresh: Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(Language::for_profile(fresh.language, false), English);
    let mut existing: Settings =
        serde_json::from_str(r#"{"onboarded":true,"stars":["team/app"]}"#).unwrap();
    assert_eq!(
        Language::for_profile(existing.language, existing.onboarded),
        French
    );
    for (lang, code) in [(French, "fr"), (English, "en")] {
        existing.language = Some(lang);
        let value = serde_json::to_value(&existing).unwrap();
        assert_eq!(value["language"], code);
        let saved: Settings = serde_json::from_value(value).unwrap();
        assert_eq!(saved, existing);
        assert_eq!(Language::for_profile(saved.language, false), lang);
        assert_eq!(Language::for_profile(saved.language, true), lang);
    }
}

#[test]
fn commands_and_background_errors_follow_the_language() {
    for (lang, action, error) in [
        (French, "Supprimer sur GitHub", "Branche invalide"),
        (English, "Delete on GitHub", "Invalid branch"),
    ] {
        lang.activate();
        assert_eq!(Action::DeleteGitHub.verb(), action);
        let msg = std::thread::spawn(|| valid_branch("-").unwrap_err().to_string())
            .join()
            .unwrap();
        assert_eq!(msg, error);
    }
}
