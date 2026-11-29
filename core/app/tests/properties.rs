// SPDX-License-Identifier: GPL-3.0-or-later

//! What holds for anything the app could keep, tried with random settings.

use std::collections::BTreeMap;

use alpaca_app::settings::Settings;
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn what_is_kept_is_read_back_as_it_was(
        kept in prop::collection::btree_map("[a-z][a-z0-9.]{0,15}", any::<String>(), 0..12),
    ) {
        let dir = std::env::temp_dir().join(format!("alpaca-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut settings = Settings::open(&dir);
        for (key, value) in &kept {
            settings.set(key, Some(value));
        }
        settings.save().unwrap();
        let again = Settings::open(&dir);
        let read: BTreeMap<String, String> = kept
            .keys()
            .map(|key| (key.clone(), again.get(key).unwrap_or("<gone>").to_string()))
            .collect();
        prop_assert_eq!(read, kept);
    }
}
