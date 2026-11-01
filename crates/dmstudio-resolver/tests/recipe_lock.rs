use dmstudio_resolver::{
    check_bundled_data, parse_recipe_lock, BundledData, BundledKind, RecipeLock, RecipeLockError,
};
use sha2::{Digest, Sha256};

const RECIPE: &str = include_str!("../../../recipes/stable-diffusion-1-5.yaml");
const FAMILY: &str = include_str!("../../../recipes/families/flux-1.yaml");
const RUNTIME: &str = "e41fbcf455e0fbb45e08bd535b00d6cba865e921";
const OTHER_RUNTIME: &str = "0123456789abcdef0123456789abcdef01234567";

fn sha256(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn entry(kind: &str, id: &str, revision: u64, digest: &str) -> String {
    format!(r#"{{"kind":"{kind}","id":"{id}","revision":{revision},"sha256":"{digest}"}}"#)
}

fn lock(entries: &[String]) -> RecipeLock {
    parse_recipe_lock(&format!(
        r#"{{"schema_version":1,"entries":[{}]}}"#,
        entries.join(",")
    ))
    .unwrap()
}

fn recipe_entry(revision: u64, digest: &str) -> String {
    entry("recipe", "stable-diffusion-1-5", revision, digest)
}

fn family_entry() -> String {
    entry("family", "flux-1", 1, &sha256(FAMILY))
}

fn bundled<'a>(recipe: &'a str) -> [BundledData<'a>; 2] {
    [
        BundledData {
            kind: BundledKind::Recipe,
            yaml: recipe,
        },
        BundledData {
            kind: BundledKind::Family,
            yaml: FAMILY,
        },
    ]
}

fn current_lock() -> RecipeLock {
    lock(&[
        recipe_entry(2, &"a".repeat(64)),
        recipe_entry(3, &sha256(RECIPE)),
        family_entry(),
    ])
}

#[test]
fn accepts_bundled_data_matching_the_latest_locked_revisions() {
    check_bundled_data(&current_lock(), &bundled(RECIPE), RUNTIME).unwrap();
}

#[test]
fn rejects_content_changed_without_a_revision_bump() {
    let tampered = format!("{RECIPE}# edited without a revision bump\n");
    let error = check_bundled_data(&current_lock(), &bundled(&tampered), RUNTIME).unwrap_err();
    assert!(
        matches!(&error, RecipeLockError::Tampered { id, revision: 3, .. } if id == "stable-diffusion-1-5"),
        "{error}"
    );
}

#[test]
fn rejects_a_bundled_revision_missing_from_a_stale_lock() {
    let stale = lock(&[recipe_entry(2, &"a".repeat(64)), family_entry()]);
    let error = check_bundled_data(&stale, &bundled(RECIPE), RUNTIME).unwrap_err();
    assert!(
        matches!(&error, RecipeLockError::Unpinned { id, revision: 3, .. } if id == "stable-diffusion-1-5"),
        "{error}"
    );
}

#[test]
fn rejects_a_bundled_revision_older_than_a_locked_release() {
    let newer = lock(&[
        recipe_entry(3, &sha256(RECIPE)),
        recipe_entry(4, &"b".repeat(64)),
        family_entry(),
    ]);
    let error = check_bundled_data(&newer, &bundled(RECIPE), RUNTIME).unwrap_err();
    assert!(
        matches!(
            &error,
            RecipeLockError::RolledBack { id, bundled: 3, locked: 4, .. } if id == "stable-diffusion-1-5"
        ),
        "{error}"
    );
}

#[test]
fn rejects_data_incompatible_with_the_pinned_runtime() {
    let error = check_bundled_data(&current_lock(), &bundled(RECIPE), OTHER_RUNTIME).unwrap_err();
    assert!(
        matches!(&error, RecipeLockError::Incompatible { id, .. } if id == "stable-diffusion-1-5"),
        "{error}"
    );
}

#[test]
fn accepts_unknown_runtime_compatibility_for_detection_only_data() {
    let lock = lock(&[family_entry()]);
    let family = [BundledData {
        kind: BundledKind::Family,
        yaml: FAMILY,
    }];
    check_bundled_data(&lock, &family, OTHER_RUNTIME).unwrap();
}

#[test]
fn rejects_a_recipe_incompatible_with_this_resolver() {
    let future = RECIPE.replacen("min: 0.1.0\n  max: 0.1.0", "min: 99.0.0\n  max: null", 1);
    assert_ne!(future, RECIPE);
    let lock = lock(&[recipe_entry(3, &sha256(&future)), family_entry()]);
    let error = check_bundled_data(&lock, &bundled(&future), RUNTIME).unwrap_err();
    assert!(
        matches!(&error, RecipeLockError::Incompatible { id, reason, .. }
            if id == "stable-diffusion-1-5" && reason.contains("resolver")),
        "{error}"
    );
}

#[test]
fn rejects_a_locked_entry_that_is_not_bundled() {
    let lock = lock(&[
        recipe_entry(3, &sha256(RECIPE)),
        family_entry(),
        entry("family", "stable-diffusion-xl", 1, &"c".repeat(64)),
    ]);
    let error = check_bundled_data(&lock, &bundled(RECIPE), RUNTIME).unwrap_err();
    assert!(
        matches!(&error, RecipeLockError::NotBundled { kind: BundledKind::Family, id } if id == "stable-diffusion-xl"),
        "{error}"
    );
}

#[test]
fn rejects_the_same_data_bundled_twice() {
    let data = [
        BundledData {
            kind: BundledKind::Recipe,
            yaml: RECIPE,
        },
        BundledData {
            kind: BundledKind::Recipe,
            yaml: RECIPE,
        },
    ];
    let lock = lock(&[recipe_entry(3, &sha256(RECIPE))]);
    assert!(matches!(
        check_bundled_data(&lock, &data, RUNTIME),
        Err(RecipeLockError::Invalid(_))
    ));
}

#[test]
fn rejects_bundled_yaml_of_the_wrong_kind() {
    let data = [BundledData {
        kind: BundledKind::Family,
        yaml: RECIPE,
    }];
    let lock = lock(&[entry("family", "stable-diffusion-1-5", 3, &sha256(RECIPE))]);
    assert!(matches!(
        check_bundled_data(&lock, &data, RUNTIME),
        Err(RecipeLockError::Invalid(_))
    ));
}

#[test]
fn lock_parsing_rejects_malformed_or_ambiguous_entries() {
    let digest = "a".repeat(64);
    let valid = entry("recipe", "stable-diffusion-1-5", 1, &digest);
    let cases = [
        r#"{"schema_version":2,"entries":[]}"#.to_owned(),
        r#"{"schema_version":1,"entries":[],"extra":true}"#.to_owned(),
        format!(
            r#"{{"schema_version":1,"entries":[{}]}}"#,
            valid.replace("}", r#","note":"x"}"#)
        ),
        format!(
            r#"{{"schema_version":1,"entries":[{}]}}"#,
            entry("plugin", "stable-diffusion-1-5", 1, &digest)
        ),
        format!(
            r#"{{"schema_version":1,"entries":[{}]}}"#,
            entry("recipe", "Not A Slug", 1, &digest)
        ),
        format!(
            r#"{{"schema_version":1,"entries":[{}]}}"#,
            entry("recipe", "stable-diffusion-1-5", 0, &digest)
        ),
        format!(
            r#"{{"schema_version":1,"entries":[{}]}}"#,
            entry("recipe", "stable-diffusion-1-5", 1, "abc")
        ),
        format!(
            r#"{{"schema_version":1,"entries":[{}]}}"#,
            entry("recipe", "stable-diffusion-1-5", 1, &"A".repeat(64))
        ),
        format!(r#"{{"schema_version":1,"entries":[{valid},{valid}]}}"#),
        format!(
            r#"{{"schema_version":1,"entries":[{valid},{}]}}"#,
            entry("recipe", "stable-diffusion-1-5", 1, &"b".repeat(64))
        ),
    ];
    for case in cases {
        assert!(
            matches!(parse_recipe_lock(&case), Err(RecipeLockError::Invalid(_))),
            "accepted {case}"
        );
    }
}

#[test]
fn the_same_id_may_be_locked_separately_as_a_recipe_and_a_family() {
    let digest = "a".repeat(64);
    parse_recipe_lock(&format!(
        r#"{{"schema_version":1,"entries":[{},{}]}}"#,
        entry("recipe", "stable-diffusion-1-5", 1, &digest),
        entry("family", "stable-diffusion-1-5", 1, &digest)
    ))
    .unwrap();
}
