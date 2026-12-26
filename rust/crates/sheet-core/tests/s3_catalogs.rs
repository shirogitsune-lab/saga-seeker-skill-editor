// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R3-S3 catalog tests: Default Skill Catalog (96), Personality Keyword Catalog (150),
//! and Voice Preset CSV Catalog (≤ 1 MiB, strict 8 columns) (S3-04, S3-05).

use sheet_core::{
    CoreError, MAX_VOICE_CSV_BYTES, PersonalityKeywordRecord, bundled_default_skill_catalog,
    bundled_personality_catalog, parse_default_skills_csv, parse_personality_catalog_csv,
    parse_voice_catalog_csv,
};

#[test]
fn s3_04_default_skills_and_personality_catalogs() {
    // 1. Default skills catalog: exact 96 records, IDs "1".."96", 32 per type.
    let skills = bundled_default_skill_catalog().expect("load bundled 96 default skills");
    assert_eq!(skills.all().len(), 96);
    assert_eq!(skills.search("", Some("肉体")).len(), 32);
    assert_eq!(skills.search("", Some("精神")).len(), 32);
    assert_eq!(skills.search("", Some("社会")).len(), 32);

    let first = skills.get_by_id("1").expect("id 1 exists");
    assert!(skills.matches_exact_selection(
        &first.id,
        &first.name,
        &first.description,
        &first.skill_type,
        &first.key
    ));
    // Changing key or description must NOT match as exact default selection.
    assert!(!skills.matches_exact_selection(
        &first.id,
        &first.name,
        &first.description,
        &first.skill_type,
        "wrong_key"
    ));
    assert!(skills.get_by_id("unknown-id").is_none());

    // Invalid default skill CSV rejected.
    assert!(matches!(
        parse_default_skills_csv(
            b"id,name,description,type,key\n1,a,b,\xe8\x82\x89\xe4\xbd\x93,k\n"
        ),
        Err(CoreError::InvalidEdit(_))
    ));

    // 2. Personality keyword catalog: exact 150 records, 4-field exact match & search.
    let pers = bundled_personality_catalog().expect("load bundled 150 personalities");
    assert_eq!(pers.all().len(), 150);
    let kw1 = pers.get_by_id(1).expect("id 1 exists");
    assert_eq!(kw1.name, "勇敢");
    assert_eq!(kw1.keyword_type, "力");
    assert_eq!(kw1.karma, "美徳");
    assert!(pers.contains_exact(kw1));

    // Altered field must not match.
    let altered = PersonalityKeywordRecord {
        id: 1,
        name: "勇敢".to_owned(),
        keyword_type: "力".to_owned(),
        karma: "悪徳".to_owned(),
    };
    assert!(!pers.contains_exact(&altered));
    assert!(!pers.search("勇敢", Some("力"), Some("美徳")).is_empty());
    assert!(pers.search("勇敢", Some("知恵"), Some("美徳")).is_empty());

    // Invalid personality CSV rejected.
    assert!(matches!(
        parse_personality_catalog_csv(b"id,name,type,karma\n0,bad,a,b\n"),
        Err(CoreError::InvalidEdit(_))
    ));
}

#[test]
fn s3_05_voice_catalog_csv_bounds_and_validation() {
    // 1. Valid synthetic UTF-8-SIG voice CSV with quoted field and search/filter.
    let valid_csv = "\u{feff}id,gender,age,mood,ja,en,zh,tone\r\n\
                     v-001,female,young,bright,\"明るい,少女\",Bright Girl,开朗少女,軽快\r\n\
                     v-002,male,adult,calm,落ち着いた男性,Calm Man,沉稳男性,低音\r\n";
    let cat = parse_voice_catalog_csv(valid_csv.as_bytes()).expect("valid voice csv");
    assert_eq!(cat.all().len(), 2);
    assert_eq!(cat.get_by_id("v-001").unwrap().ja, "明るい,少女");
    assert!(cat.is_known_id("v-002"));
    assert!(!cat.is_known_id("unknown-voice"));
    assert_eq!(
        cat.search("", Some("female"), Some("young"), Some("bright"))
            .len(),
        1
    );
    assert_eq!(cat.search("低音", None, None, None).len(), 1);

    // 2. Duplicate ID rejected.
    let dup_csv = "id,gender,age,mood,ja,en,zh,tone\n\
                   v-001,female,young,bright,a,b,c,d\n\
                   v-001,male,adult,calm,e,f,g,h\n";
    assert!(matches!(
        parse_voice_catalog_csv(dup_csv.as_bytes()),
        Err(CoreError::InvalidEdit(_))
    ));

    // 3. Invalid enum value, missing column, NUL byte, bare quote, invalid UTF-8, empty catalog.
    assert!(
        parse_voice_catalog_csv(
            b"id,gender,age,mood,ja,en,zh,tone\nv-1,other,young,bright,a,b,c,d\n"
        )
        .is_err()
    );
    assert!(
        parse_voice_catalog_csv(b"id,gender,age,mood,ja,en,zh\nv-1,male,adult,calm,a,b,c\n")
            .is_err()
    );
    assert!(
        parse_voice_catalog_csv(
            b"id,gender,age,mood,ja,en,zh,tone\nv-1,male,adult,calm,a\0b,c,d,e\n"
        )
        .is_err()
    );
    assert!(
        parse_voice_catalog_csv(
            b"id,gender,age,mood,ja,en,zh,tone\nv-1,male,adult,calm,a\"b,c,d,e\n"
        )
        .is_err()
    );
    assert!(parse_voice_catalog_csv(&[0xff, 0xfe, 0xfd]).is_err());
    assert!(parse_voice_catalog_csv(b"id,gender,age,mood,ja,en,zh,tone\n").is_err());

    // 4. Exact 1 MiB boundary accepted; 1 MiB + 1 byte rejected with InputTooLarge.
    let header = b"id,gender,age,mood,ja,en,zh,tone\n";
    let prefix = b"v-exact,female,adult,calm,ja,en,zh,";
    let mut exact_1mib = Vec::with_capacity(MAX_VOICE_CSV_BYTES);
    exact_1mib.extend_from_slice(header);
    exact_1mib.extend_from_slice(prefix);
    exact_1mib.resize(MAX_VOICE_CSV_BYTES - 1, b'x');
    exact_1mib.push(b'\n');
    assert_eq!(exact_1mib.len(), MAX_VOICE_CSV_BYTES);
    let cat_1mib = parse_voice_catalog_csv(&exact_1mib).expect("exact 1 MiB must succeed");
    assert_eq!(cat_1mib.all().len(), 1);

    let mut over_1mib = exact_1mib;
    over_1mib.push(b'\n');
    assert_eq!(over_1mib.len(), MAX_VOICE_CSV_BYTES + 1);
    assert!(matches!(
        parse_voice_catalog_csv(&over_1mib),
        Err(CoreError::InputTooLarge { .. })
    ));
}
