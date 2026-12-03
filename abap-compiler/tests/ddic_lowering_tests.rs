use abap_compiler::ddic::{Ddic, DdicType, TableType};
use abap_compiler::dynpro::FieldType;
use abap_compiler::inspect::abap::parse_l1;
use abap_compiler::lower::lower_program_with;

fn ddic() -> Ddic {
    Ddic {
        structs: vec![(
            "zt".to_string(),
            vec![
                ("name".to_string(), DdicType::Char(10)),
                ("menge".to_string(), DdicType::Int),
            ],
        )],
        keys: vec![],
        elements: vec![("zmenge".to_string(), DdicType::Int)],
        conversions: vec![],
        table_types: vec![],
        skipped: vec![],
        functions: vec![],
    }
}

#[test]
fn ddic_struct_is_usable_in_program() {
    let prog = parse_l1(
        "REPORT zt.\nDATA ls TYPE zt.\nDATA lv TYPE zmenge.\nls-menge = 4.\nlv = ls-menge.\n",
    );
    let ir = lower_program_with(&prog, &ddic()).expect("DDIC types must be known");
    assert!(ir
        .structs
        .iter()
        .any(|s| s.name == "zt" && s.fields.len() == 2));
}

#[test]
fn unknown_ddic_type_is_reported_as_error() {
    // Ein DDIC-Typ, der weder im Export noch in der Quelle steht, ist ein Fehler (FR-010)
    let prog = parse_l1("REPORT zt.\nDATA ls TYPE zunbekannt.\n");
    let errors = lower_program_with(&prog, &ddic()).unwrap_err();
    assert_eq!(errors[0].line, 2);
    assert_eq!(errors[0].message, "Unknown type 'zunbekannt'");
}

/// DDIC für die FR-007-Fälle: nicht abbildbare Typen, INCLUDE, Tabellentyp, Dynpro-Datenelemente.
fn ddic_fr007() -> Ddic {
    let fltp = "has DDIC type FLTP, which is not supported yet";
    Ddic {
        structs: vec![
            (
                "zd".to_string(),
                vec![
                    ("preis".to_string(), DdicType::Unsupported(fltp.to_string())),
                    ("name".to_string(), DdicType::Char(4)),
                ],
            ),
            (
                "zinc".to_string(),
                vec![
                    ("x".to_string(), DdicType::Char(2)),
                    ("y".to_string(), DdicType::Int),
                ],
            ),
            (
                "zout".to_string(),
                vec![
                    ("a".to_string(), DdicType::Char(1)),
                    ("x".to_string(), DdicType::Char(2)),
                    ("y".to_string(), DdicType::Int),
                    ("c".to_string(), DdicType::Char(3)),
                ],
            ),
            ("zs".to_string(), vec![("kunnr".to_string(), DdicType::Int)]),
        ],
        keys: vec![],
        elements: vec![
            (
                "zfloat".to_string(),
                DdicType::Unsupported(fltp.to_string()),
            ),
            ("zkunnr".to_string(), DdicType::Int),
            ("znumc".to_string(), DdicType::Numc(4)),
            ("zconv".to_string(), DdicType::Char(18)),
        ],
        conversions: vec![("zconv".to_string(), "ALPHA".to_string())],
        table_types: vec![
            (
                "zt_ok".to_string(),
                TableType::Standard {
                    row: "zs".to_string(),
                },
            ),
            (
                "zt_sorted".to_string(),
                TableType::Unsupported(
                    "has table access mode S, which is not supported yet".to_string(),
                ),
            ),
        ],
        skipped: vec![],
        functions: vec![],
    }
}

#[test]
fn unsupported_element_is_reported_at_use_with_type_name() {
    let prog = parse_l1("REPORT zt.\nDATA lv TYPE zfloat.\n");
    let errors = lower_program_with(&prog, &ddic_fr007()).unwrap_err();
    assert_eq!(errors[0].line, 2);
    assert_eq!(
        errors[0].message,
        "type 'zfloat' is not supported: has DDIC type FLTP, which is not supported yet"
    );
}

#[test]
fn unsupported_component_is_reported_with_structure_and_component_name() {
    let prog = parse_l1("REPORT zt.\nDATA ls TYPE zd.\n");
    let errors = lower_program_with(&prog, &ddic_fr007()).unwrap_err();
    assert_eq!(
        errors[0].message,
        "type 'zd-preis' is not supported: has DDIC type FLTP, which is not supported yet"
    );
}

#[test]
fn dynpro_field_of_data_element_gets_the_type_of_its_base_type() {
    // FR-007: ein Datenelement mit Basistyp ist als Dynpro-Feld erlaubt, wie der Basistyp selbst
    let prog = parse_l1("REPORT zt.\nDATA zk TYPE zkunnr.\nDATA zn TYPE znumc.\n");
    let ir = lower_program_with(&prog, &ddic_fr007()).expect("DDIC types are known");
    assert_eq!(ir.field_types.get("zk"), Some(&FieldType::Int));
    assert_eq!(ir.field_types.get("zn"), Some(&FieldType::Numc(4)));
}

#[test]
fn dynpro_field_of_data_element_with_conversion_routine_is_not_a_dynpro_type() {
    // FR-005: das Dynpro wendet Konvertierungsroutinen nicht an, daher kein Dynpro-Typ
    let prog = parse_l1("REPORT zt.\nDATA zc TYPE zconv.\n");
    let ir = lower_program_with(&prog, &ddic_fr007()).expect("ALPHA translates");
    assert_eq!(ir.field_types.get("zc"), Some(&FieldType::Other));
}

#[test]
fn include_is_flattened_in_place_in_the_program_structure() {
    let prog = parse_l1("REPORT zt.\nDATA ls TYPE zout.\n");
    let ir = lower_program_with(&prog, &ddic_fr007()).expect("DDIC types are known");
    let zout = ir
        .structs
        .iter()
        .find(|s| s.name == "zout")
        .expect("zout is defined");
    let names: Vec<&str> = zout.fields.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, vec!["a", "x", "y", "c"]);
}

#[test]
fn standard_table_type_is_usable_as_type_of_a_data_object() {
    let prog = parse_l1(
        "REPORT zt.\nDATA lt TYPE zt_ok.\nDATA ls TYPE zs.\nls-kunnr = 7.\nAPPEND ls TO lt.\n",
    );
    lower_program_with(&prog, &ddic_fr007()).expect("standard table type translates");
}

#[test]
fn sorted_table_type_is_reported_at_use() {
    let prog = parse_l1("REPORT zt.\nDATA lt TYPE zt_sorted.\n");
    let errors = lower_program_with(&prog, &ddic_fr007()).unwrap_err();
    assert_eq!(
        errors[0].message,
        "type 'zt_sorted' is not supported: has table access mode S, which is not supported yet"
    );
}
