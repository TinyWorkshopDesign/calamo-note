//! Tables: what people do with them (materials, expenses, calculations), with invented
//! data, and what must hold when things move, are deleted, or change on two devices.

use notation_core::geometry::Affine;
use notation_core::sheet::look::{CellLook, LookKind, Why};
use notation_core::sheet::Value;
use notation_core::table::*;
use notation_core::{vault, Locale, Notebook, PageTemplate, RawSample, StrokeStyle, Tool};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let dir = std::env::temp_dir().join(format!("notation-tables-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }

    fn notebook(&self, name: &str, device: &str) -> Notebook {
        Notebook::create(&self.0.join(name), device, name, "Workshop", PageTemplate::Blank).unwrap()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Row and column of `B2`, as they are now.
fn cell(nb: &Notebook, table: &str, at: &str) -> (String, String) {
    let t = nb.document().tables.get(table).unwrap();
    let column = (at.as_bytes()[0] - b'A') as usize;
    let row: usize = at[1..].parse().unwrap();
    let id = |axis: AxisKind, i: usize| t.axis(axis).visible().nth(i).unwrap_or_else(|| panic!("no {at}")).id.clone();
    (id(AxisKind::Row, row - 1), id(AxisKind::Column, column))
}

fn put(nb: &mut Notebook, table: &str, at: &str, text: &str) {
    let (r, c) = cell(nb, table, at);
    nb.set_cell(table, (&r, &c), text, &Locale::italian());
}

fn fill(nb: &mut Notebook, table: &str, rows: &[&[&str]]) {
    for (r, row) in rows.iter().enumerate() {
        for (c, text) in row.iter().enumerate().filter(|(_, t)| !t.is_empty()) {
            put(nb, table, &format!("{}{}", (b'A' + c as u8) as char, r + 1), text);
        }
    }
}

/// What a cell shows, in Italian.
fn shown(nb: &Notebook, table: &str, at: &str) -> String {
    let (r, c) = cell(nb, table, at);
    let view = nb.tables(None, &Locale::italian()).into_iter().find(|t| t.id == table).unwrap();
    let (r, c) = (view.rows.iter().position(|l| l.id == r), view.columns.iter().position(|l| l.id == c));
    view.cells.iter().find(|x| Some(x.row) == r && Some(x.column) == c).map(|x| x.text.replace('\u{a0}', " ")).unwrap_or_default()
}

fn input(nb: &Notebook, table: &str, at: &str) -> String {
    let (r, c) = cell(nb, table, at);
    nb.cell_input(table, (&r, &c), &Locale::italian()).unwrap()
}

fn row(nb: &Notebook, table: &str, n: usize) -> String {
    cell(nb, table, &format!("A{n}")).0
}

/// Everything the tables show, to compare it on two devices.
fn all(nb: &Notebook) -> String {
    format!("{:?}", nb.tables(None, &Locale::default()))
}

fn add(nb: &mut Notebook, page: &str, rows: usize, columns: usize, name: &str) -> String {
    nb.add_table(page, (40.0, 60.0), 400.0, rows, columns, name).unwrap()
}

/// Materials with their totals, on the first page.
fn materials(nb: &mut Notebook) -> String {
    let page = nb.page_ids()[0].clone();
    let t = add(nb, &page, 7, 4, "Materiali");
    fill(
        nb,
        &t,
        &[
            &["Pezzo", "Quantità", "Prezzo", "Totale"],
            &["Profilato 20x20", "4", "€ 7,35", "=B2*C2"],
            &["Vite M5x12", "48", "€ 0,07", "=B3*C3"],
            &["Resistenza 0603", "25", "€ 0,012", "=B4*C4"],
            &["Totale", "", "", "=SOMMA(D2:D4)"],
            &["IVA", "", "22%", "=ARROTONDA(D5*C6;2)"],
            &["Totale con IVA", "", "", "=D5+D6"],
        ],
    );
    t
}

#[test]
fn a_list_of_materials_and_calculations_on_another_page() {
    let temp = Temp::new("materials");
    let mut nb = temp.notebook("n", "aaaa");
    let list = materials(&mut nb);
    assert_eq!(["D2", "D3", "D4", "D5", "D6", "D7"].map(|c| shown(&nb, &list, c)), ["29,40 €", "3,36 €", "0,30 €", "33,06 €", "7,27 €", "40,33 €"]);
    assert_eq!(["C2", "C4"].map(|c| shown(&nb, &list, c)), ["7,35 €", "0,012 €"]);
    // Codes stay as written, and the format is not the value.
    put(&mut nb, &list, "A4", "0603");
    assert_eq!(shown(&nb, &list, "A4"), "0603");

    // Ink on a page leaves how its tables look alone; a cell on it does not.
    let page = nb.page_ids()[0].clone();
    let seen = |nb: &Notebook| (nb.info().pages[0].revision, nb.info().pages[0].tables_revision);
    let before = seen(&nb);
    let text = serde_json::json!({ "page": page, "x": 0, "y": 0, "width": 9000, "height": 2000, "angle": 0, "text": "Note", "font": "sans", "size": 1600, "color": "#000000ff" });
    nb.add_text(serde_json::from_value(text).unwrap()).unwrap();
    let after = seen(&nb);
    assert!(after.0 > before.0 && after.1 == before.1 && before.1 > 0);
    put(&mut nb, &list, "A4", "0604");
    assert!(seen(&nb).1 > after.1);

    let page = nb.add_page(PageTemplate::Grid);
    let sums = add(&mut nb, &page, 6, 2, "Calcoli tecnici");
    fill(
        &mut nb,
        &sums,
        &[
            &["Grandezza", "Valore"],
            &["Costo per pezzo", "=Materiali!D7/SOMMA(materiali!B2:B4)"],
            &["Raggio", "2,5"],
            &["Area", "=PI.GRECO()*B3^2"],
            &["Forza a 30°", "=100*SEN(30°)"],
            &["Diagonale", "=RADQ(3^2+4^2)-ASS(-1)"],
        ],
    );
    assert_eq!(["B2", "B4", "B5", "B6"].map(|c| shown(&nb, &sums, c)), ["0,52 €", "19,6349540849", "50", "4"]);
    // A change on the first page is seen on the second, which has to be drawn again.
    let revision = nb.info().pages[1].revision;
    put(&mut nb, &list, "B2", "8");
    assert_eq!((shown(&nb, &list, "D7"), shown(&nb, &sums, "B2")), ("76,20 €".into(), "0,94 €".into()));
    assert!(nb.info().pages[1].revision > revision);
    // One that nobody else reads does not touch the others.
    let revision = nb.info().pages[0].revision;
    put(&mut nb, &sums, "B3", "3");
    assert_eq!(nb.info().pages[0].revision, revision);

    let (before, formula) = (all(&nb), input(&nb, &sums, "B2"));
    nb.flush().unwrap();
    let mut again = Notebook::open(&temp.0.join("n"), "bbbb").unwrap();
    assert_eq!(all(&again), before);
    assert_eq!((formula.as_str(), input(&again, &sums, "B2").as_str()), ("=Materiali!D7/SOMMA(Materiali!B2:B4)", "=Materiali!D7/SOMMA(Materiali!B2:B4)"));
    let (r, c) = cell(&again, &sums, "B2");
    assert_eq!(again.cell_input(&sums, (&r, &c), &Locale::default()).unwrap(), "=Materiali!D7/SUM(Materiali!B2:B4)");
    // The links still work after opening it again.
    put(&mut again, &list, "B2", "4");
    assert_eq!(shown(&again, &sums, "B2"), "0,52 €");
}

#[test]
fn expenses_by_category() {
    let temp = Temp::new("expenses");
    let mut nb = temp.notebook("n", "aaaa");
    let page = nb.page_ids()[0].clone();
    let spent = add(&mut nb, &page, 6, 4, "Spese");
    fill(
        &mut nb,
        &spent,
        &[
            &["Data", "Voce", "Categoria", "Importo"],
            &["03/12/2026", "Filo PLA", "Stampa 3D", "21,90 €"],
            &["2026-12-05", "Punte 3 mm", "Officina", "8,40 €"],
            &["9/12/26", "Saldatore", "Elettronica", "64,50 €"],
            &["12/12/2026", "Stagno", "elettronica", "11,20 €"],
            &["Totale", "", "", "=SOMMA(D2:D5)"],
        ],
    );
    let by = add(&mut nb, &page, 4, 3, "Per categoria");
    fill(&mut nb, &by, &[&["Categoria", "Totale", "Voci"], &["Elettronica"], &["Officina"], &["Stampa 3D"]]);
    put(&mut nb, &by, "B2", "=SOMMA.SE(Spese!C2:C5;A2;Spese!D2:D5)");
    put(&mut nb, &by, "C2", "=CONTA.SE(Spese!$C$2:$C$5;A2)");
    for column in ["B", "C"] {
        let id = |nb: &Notebook, n: usize| cell(nb, &by, &format!("{column}{n}"));
        let (from, to) = (id(&nb, 2), [id(&nb, 3), id(&nb, 4)]);
        assert!(nb.fill_cells(&by, (&from.0, &from.1), &to.each_ref().map(|c| (&*c.0, &*c.1))));
    }
    let show = |nb: &Notebook| ["B2", "C2", "B3", "C3", "B4", "C4"].map(|c| shown(nb, &by, c));
    assert_eq!(show(&nb), ["75,70 €", "2", "8,40 €", "1", "21,90 €", "1"]);
    assert_eq!((shown(&nb, &spent, "A3"), shown(&nb, &spent, "D6")), ("05/12/2026".into(), "106,00 €".into()));

    // One more at the end counts in every total.
    let new = nb.insert_lines(&spent, AxisKind::Row, None, 1);
    assert_eq!(row(&nb, &spent, 6), new[0]);
    for (at, text) in [("A6", "20/12/2026"), ("B6", "Fresa"), ("C6", "Officina"), ("D6", "15,00 €")] {
        put(&mut nb, &spent, at, text);
    }
    assert_eq!((shown(&nb, &spent, "D7"), show(&nb)), ("121,00 €".into(), ["75,70 €", "2", "23,40 €", "2", "21,90 €", "1"].map(String::from)));
    assert_eq!(input(&nb, &spent, "D7"), "=SOMMA(D2:D6)");
    assert_eq!(input(&nb, &by, "B4"), "=SOMMA.SE(Spese!C2:C6;A4;Spese!D2:D6)");

    // Conditions, dates as numbers of days.
    let page = nb.add_page(PageTemplate::Blank);
    let t = add(&mut nb, &page, 1, 1, "Prova");
    for (formula, result) in [
        ("=SOMMA.SE(Spese!D2:D6;\">=15\")", "101,40 €"),
        ("=CONTA.SE(Spese!A2:A6;\">08/12/2026\")", "3"),
        ("=CONTA.SE(Spese!C2:C6;\"<>officina\")", "3"),
        ("=Spese!A6-Spese!A2", "17"),
        ("=Spese!A6+30", "19/01/2027"),
        ("=MAX(Spese!A2:A6)", "20/12/2026"),
        ("=MEDIA(Spese!D2:D6)", "24,20 €"),
        ("=CONTA(Spese!B2:D6)", "5"),
        ("=SOMMA.SE(Spese!D2:D6;1;Spese!D2:D3)", "#VALORE!"),
        ("=CONTA.SE(3;1)", "#VALORE!"),
    ] {
        put(&mut nb, &t, "A1", formula);
        assert_eq!(shown(&nb, &t, "A1"), result, "{formula}");
    }
    assert_eq!(input(&nb, &t, "A1"), "=CONTA.SE(3;1)");
}

#[test]
fn formulas() {
    let temp = Temp::new("formulas");
    let mut nb = temp.notebook("n", "aaaa");
    let page = nb.page_ids()[0].clone();
    let t = add(&mut nb, &page, 5, 5, "T");
    fill(&mut nb, &t, &[&["x"], &["2", "3", "testo", "0,1", "0,2"]]);
    for (formula, result) in [
        ("=1+2*3-4/2", "5"),
        ("=-2^2", "-4"),
        ("=2^3^2", "512"),
        ("=(A2+B2)*2", "10"),
        ("=D2+E2", "0,3"),
        ("=D2+E2=0,3", "VERO"),
        ("=1000000,1-1000000", "0,1"),
        ("=200*15%", "30"),
        ("=22%", "22%"),
        ("=A2<>B2", "VERO"),
        ("=A2>=3", "FALSO"),
        ("=\"Uno\"=\"uno\"", "VERO"),
        ("=C2=A2", "FALSO"),
        ("=C2>A2", "#VALORE!"),
        ("=C2+1", "#VALORE!"),
        ("=A4+1", "1"),
        ("=A4", "0"),
        ("=SOMMA(A2:E2;10)", "15,3"),
        ("=MIN(A2:E2)", "0,1"),
        ("=MEDIA(A4:B4)", "#DIV/0!"),
        ("=1/0", "#DIV/0!"),
        ("=SE(A2>1;\"alto\";1/0)", "alto"),
        ("=SE(A2>5;1)", "FALSO"),
        ("=ARROTONDA(2,675;2)", "2,68"),
        ("=ARROTONDA(1234;-2)", "1200"),
        ("=SOMMA(A2:B2)/3", "1,66666666667"),
        ("=TAN(45)+COS(60)+SEN(180)", "1,5"),
        ("=TAN(90)", "#DIV/0!"),
        ("=RADQ(-1)", "#NUM!"),
        ("=10^400", "#NUM!"),
        ("=A2:B2", "#VALORE!"),
        ("=PIPPO(1)", "#NOME?"),
        ("=Altrove!A1", "#NOME?"),
        ("=SOMMA(1", "#ERRORE!"),
        ("=Z9", "#RIF!"),
        ("=", "#ERRORE!"),
        ("'=1+1", "=1+1"),
    ] {
        put(&mut nb, &t, "A5", formula);
        assert_eq!(shown(&nb, &t, "A5"), result, "{formula}");
        // Written again as it was read, it is the same.
        let text = input(&nb, &t, "A5");
        let before = nb.info().revision;
        put(&mut nb, &t, "A5", &text);
        assert_eq!(nb.info().revision, before, "{formula} {text}");
    }
    // With a point for decimals.
    let (r, c) = cell(&nb, &t, "A5");
    assert!(nb.set_cell(&t, (&r, &c), "=ROUND(SUM(A2,1.25),1)", &Locale::default()));
    assert_eq!((shown(&nb, &t, "A5"), input(&nb, &t, "A5")), ("3,3".into(), "=ARROTONDA(SOMMA(A2;1,25);1)".into()));
}

#[test]
fn a_format_changes_what_is_seen_and_not_the_value() {
    let temp = Temp::new("formats");
    let mut nb = temp.notebook("n", "aaaa");
    let page = nb.page_ids()[0].clone();
    let t = add(&mut nb, &page, 4, 2, "T");
    fill(&mut nb, &t, &[&["Valore", "Doppio"], &["1234,5678", "=A2*2"]]);
    let (r, c) = cell(&nb, &t, "A2");
    let style = |format, decimals| Some(CellStyle { format, decimals, ..CellStyle::default() });
    for (style, text) in [
        (style(Format::Number, Some(2)), "1.234,57"),
        (style(Format::Currency, None), "1.234,57 €"),
        (style(Format::Percent, Some(0)), "123.457%"),
        (style(Format::Date, None), "18/05/1903"),
        (style(Format::Text, None), "1234,5678"),
        (None, "1234,5678"),
    ] {
        assert!(nb.set_cell_style(&t, &[(&r, &c)], style));
        assert_eq!(shown(&nb, &t, "A2"), text);
        assert_eq!(nb.document().tables.value(&t, &r, &c), Some(&Value::Number(1234.5678)));
    }
    assert_eq!(shown(&nb, &t, "B2"), "2469,1356");
    // A share is shown with two decimals at most.
    let b = cell(&nb, &t, "B1").1;
    put(&mut nb, &t, "B3", "=1/3");
    let r3 = row(&nb, &t, 3);
    assert!(nb.set_cell_style(&t, &[(&r3, &b)], style(Format::Percent, None)));
    assert_eq!(shown(&nb, &t, "B3"), "33,33%");
    // A column gives its look to the rows that come after, and to what is made of it.
    assert!(nb.set_column_style(&t, &c, style(Format::Currency, None).unwrap()));
    nb.insert_lines(&t, AxisKind::Row, None, 1);
    put(&mut nb, &t, "A5", "3");
    assert_eq!((shown(&nb, &t, "A5"), shown(&nb, &t, "B2")), ("3,00 €".into(), "2.469,14 €".into()));
    // Codes in a column of text are not numbers.
    let b = cell(&nb, &t, "B1").1;
    nb.set_column_style(&t, &b, style(Format::Text, None).unwrap());
    put(&mut nb, &t, "B3", "1206");
    let r = row(&nb, &t, 3);
    assert_eq!(nb.document().tables.value(&t, &r, &b), Some(&Value::Text("1206".into())));
}

#[test]
fn references_follow_what_moves() {
    let temp = Temp::new("moves");
    let mut nb = temp.notebook("n", "aaaa");
    let list = materials(&mut nb);
    let page = nb.page_ids()[0].clone();
    let other = add(&mut nb, &page, 3, 1, "Altro");
    put(&mut nb, &other, "A1", "=Materiali!C3");
    put(&mut nb, &other, "A2", "=SOMMA(Materiali!D3:D4)");
    put(&mut nb, &other, "A3", "=Materiali!D7");
    let show = |nb: &Notebook| ["A1", "A2", "A3"].map(|c| shown(nb, &other, c));
    let before = show(&nb);
    assert_eq!(before, ["0,07 €", "3,66 €", "40,33 €"]);

    // A row above, a column before, a new name.
    let (first, column) = (row(&nb, &list, 2), cell(&nb, &list, "B1").1);
    assert_eq!(nb.insert_lines(&list, AxisKind::Row, Some((&first, false)), 2).len(), 2);
    nb.insert_lines(&list, AxisKind::Column, Some((&column, false)), 1);
    assert_eq!(nb.rename_table(&list, " Distinta  base ").as_deref(), Some("Distinta base"));
    assert_eq!(show(&nb), before);
    assert_eq!((input(&nb, &other, "A1"), input(&nb, &other, "A2")), ("='Distinta base'!D5".into(), "=SOMMA('Distinta base'!E5:E6)".into()));
    assert_eq!(input(&nb, &list, "E7"), "=SOMMA(E2:E6)");
    for _ in 0..3 {
        assert!(nb.undo());
    }
    assert_eq!((show(&nb), input(&nb, &other, "A1")), (before.clone(), "=Materiali!C3".into()));

    // An order that changes: the cell is still the same one, the area the same rows.
    let screws = row(&nb, &list, 3);
    assert!(nb.move_line(&list, AxisKind::Row, &screws, 1));
    assert_eq!((show(&nb), input(&nb, &other, "A1")), (["0,07 €", "0,30 €", "40,33 €"].map(String::from), "=Materiali!C2".into()));
    assert!(nb.undo());
    let last = row(&nb, &list, 4);
    assert!(nb.move_line(&list, AxisKind::Row, &last, 2));
    assert_eq!((show(&nb), input(&nb, &other, "A2")), (before.clone(), "=SOMMA(Materiali!D3:D4)".into()));
    assert!(nb.undo());
    // Rows stay among those of their kind.
    let total = row(&nb, &list, 5);
    assert!(!nb.move_line(&list, AxisKind::Row, &total, 0));
    assert!(nb.move_line(&list, AxisKind::Row, &screws, 99));
    assert_eq!(row(&nb, &list, 4), screws);
    assert_eq!(shown(&nb, &list, "D5"), "33,06 €");
    assert!(nb.undo());

    // Deleted rows leave an area, and a single cell is an error until it is back.
    assert!(nb.delete_lines(&list, AxisKind::Row, &[&screws]));
    assert_eq!((show(&nb), input(&nb, &other, "A1")), (["#RIF!", "0,30 €", "36,23 €"].map(String::from), "=#RIF!".into()));
    assert!(nb.undo());
    assert_eq!(show(&nb), before);
    let all_rows: Vec<String> = (1..=7).map(|n| row(&nb, &list, n)).collect();
    assert!(!nb.delete_lines(&list, AxisKind::Row, &all_rows.iter().map(|r| &**r).collect::<Vec<_>>()));
}

#[test]
fn a_deleted_table_leaves_errors_until_it_is_back() {
    let temp = Temp::new("deleted");
    let mut nb = temp.notebook("n", "aaaa");
    let list = materials(&mut nb);
    let page = nb.add_page(PageTemplate::Blank);
    let other = add(&mut nb, &page, 2, 1, "Altro");
    put(&mut nb, &other, "A1", "=Materiali!D7*2");
    put(&mut nb, &other, "A2", "=SE(VERO;1;A1)");
    assert_eq!(nb.document().tables.readers_of(&[&list]), 1);
    let before = all(&nb);
    assert!(nb.delete_table(&list));
    assert_eq!((shown(&nb, &other, "A1"), shown(&nb, &other, "A2"), input(&nb, &other, "A1")), ("#RIF!".into(), "1".into(), "=#RIF!*2".into()));
    nb.flush().unwrap();
    let again = Notebook::open(&temp.0.join("n"), "aaaa").unwrap();
    assert_eq!(all(&again), all(&nb));
    assert!(nb.undo());
    assert_eq!(all(&nb), before);
    // The same with its page.
    let first = nb.page_ids()[0].clone();
    assert!(nb.delete_page(&first));
    assert_eq!(shown(&nb, &other, "A1"), "#RIF!");
    assert!(nb.undo());
    assert_eq!(all(&nb), before);
    assert!(nb.redo() && nb.undo());
    assert_eq!(all(&nb), before);
}

#[test]
fn cycles_and_errors_stop_nothing() {
    let temp = Temp::new("cycles");
    let mut nb = temp.notebook("n", "aaaa");
    let page = nb.page_ids()[0].clone();
    let (a, b) = (add(&mut nb, &page, 4, 3, "Uno"), add(&mut nb, &page, 4, 3, "Due"));
    put(&mut nb, &a, "A2", "=Due!A2+1");
    put(&mut nb, &b, "A2", "=Uno!B2");
    put(&mut nb, &a, "B2", "5");
    assert_eq!(shown(&nb, &a, "A2"), "6");
    // Through another table, then through itself.
    put(&mut nb, &a, "B2", "=A2");
    put(&mut nb, &a, "C2", "=A2*2");
    put(&mut nb, &a, "C3", "7");
    assert_eq!(["A2", "B2", "C2", "C3"].map(|c| shown(&nb, &a, c)), ["#CICLO!", "#CICLO!", "#CICLO!", "7"]);
    nb.flush().unwrap();
    assert_eq!(all(&Notebook::open(&temp.0.join("n"), "x").unwrap()), all(&nb));
    put(&mut nb, &a, "B2", "1");
    assert_eq!(["A2", "B2", "C2"].map(|c| shown(&nb, &a, c)), ["2", "1", "4"]);
    put(&mut nb, &b, "B2", "=SOMMA(A2:C2)");
    assert_eq!(shown(&nb, &b, "B2"), "#CICLO!");
    put(&mut nb, &b, "B2", "=B2");
    assert_eq!(shown(&nb, &b, "B2"), "#CICLO!");
}

/// What the app shows while a formula is written, before it is in the notebook.
#[test]
fn a_formula_being_written() {
    let temp = Temp::new("look");
    let mut nb = temp.notebook("n", "aaaa");
    let list = materials(&mut nb);
    let page = nb.page_ids()[0].clone();
    let other = add(&mut nb, &page, 5, 3, "Prezzi 2026");
    put(&mut nb, &other, "A2", "2,5");
    put(&mut nb, &other, "C2", "=A2/B2");
    let look = |nb: &Notebook, t: &str, at: &str, text: &str| {
        let (r, c) = cell(nb, t, at);
        nb.cell_look(t, (&r, &c), text, &Locale::italian()).unwrap()
    };
    let refs = |l: &CellLook| l.refs.iter().map(|r| (r.start, r.length, r.rows, r.columns)).collect::<Vec<_>>();
    let before = all(&nb);

    let l = look(&nb, &list, "D5", "=SOMMA(D2:D4)");
    assert_eq!((l.result.replace('\u{a0}', " ").as_str(), l.error, l.kind), ("33,06 €", None, LookKind::Formula));
    assert_eq!(refs(&l), [(7, 5, [1, 3], [3, 3])]);
    // Half written: an error, but the cells are known. Letters of two units and spaces count.
    let l = look(&nb, &list, "D5", " =\"🍎\" & B2+(D2:D4;");
    assert_eq!((l.error, refs(&l)), (Some(ErrorKind::Syntax), vec![]));
    let l = look(&nb, &list, "D5", " =SE(\"🍎\"=\"\";B2; 'Prezzi 2026'!A2 *(D2:D4");
    assert_eq!(refs(&l), [(13, 2, [1, 1], [1, 1]), (17, 16, [1, 1], [0, 0]), (36, 5, [1, 3], [3, 3])]);
    assert_eq!(l.refs[1].table, other);
    // As it would be: also what it can not be.
    assert_eq!(look(&nb, &list, "D2", "=D7").error, Some(ErrorKind::Cycle));
    assert_eq!(look(&nb, &list, "D2", "=D2").error, Some(ErrorKind::Cycle));
    let l = look(&nb, &list, "B2", "€ 1234,5");
    assert_eq!((l.result.replace('\u{a0}', " ").as_str(), l.kind, l.shown), ("1.234,50 €", LookKind::Number, Format::Currency));
    assert_eq!(look(&nb, &list, "B2", "ciao").kind, LookKind::Text);

    let cause = |nb: &Notebook, t: &str, at: &str| look(nb, t, at, &input(nb, t, at)).cause.map(|c| (c.why, c.name));
    assert_eq!(cause(&nb, &other, "C2"), Some((Why::Empty, "B2".into())));
    assert_eq!(cause(&nb, &list, "D7"), None);
    put(&mut nb, &other, "B2", "0");
    put(&mut nb, &other, "C3", "='Prezzi 2026'!C2+1");
    put(&mut nb, &other, "A4", "molto");
    put(&mut nb, &other, "C4", "=2*(A4+1)");
    put(&mut nb, &other, "C5", "=10/(3-MEDIA(B3:B5))");
    assert_eq!(cause(&nb, &other, "C2"), Some((Why::Zero, "B2".into())));
    assert_eq!(cause(&nb, &other, "C3"), Some((Why::Error, "C2".into())));
    assert_eq!(cause(&nb, &other, "C4"), Some((Why::Text, "A4".into())));
    assert_eq!(cause(&nb, &other, "C5"), Some((Why::Empty, "B3".into())));
    // Seen from another table, with its name.
    let l = look(&nb, &list, "D5", "='Prezzi 2026'!C2");
    assert_eq!((l.error, l.cause.map(|c| c.name)), (Some(ErrorKind::Division), Some("'Prezzi 2026'!C2".into())));
    assert_ne!(all(&nb), before);
    let before = all(&nb);
    look(&nb, &list, "D5", "=1");
    assert_eq!(all(&nb), before);
    assert!(nb.select_table(&other) && nb.selection_table_ids() == [other.clone()]);
}

#[test]
fn rows_added_at_the_end_are_in_the_totals() {
    let temp = Temp::new("end");
    let mut nb = temp.notebook("n", "aaaa");
    let list = materials(&mut nb);
    let t = |nb: &Notebook| nb.document().tables.get(&list).unwrap().rows.body();
    // The total and what is under it are not materials.
    assert_eq!(t(&nb), 1..4);
    nb.insert_lines(&list, AxisKind::Row, None, 1);
    fill(&mut nb, &list, &[&[], &[], &[], &[], &["Dado M5", "10", "1,00 €"]]);
    // The formula of its row came by itself.
    assert_eq!((shown(&nb, &list, "D5"), input(&nb, &list, "D5")), ("10,00 €".into(), "=B5*C5".into()));
    assert_eq!((shown(&nb, &list, "D6"), input(&nb, &list, "D6"), shown(&nb, &list, "D8")), ("43,06 €".into(), "=SOMMA(D2:D5)".into(), "52,53 €".into()));
    // Right above the total, and in the middle.
    let total = row(&nb, &list, 6);
    nb.insert_lines(&list, AxisKind::Row, Some((&total, false)), 1);
    put(&mut nb, &list, "C6", "2");
    put(&mut nb, &list, "B6", "3");
    assert_eq!(shown(&nb, &list, "D7"), "49,06 €");
    for _ in 0..3 {
        nb.undo();
    }
    assert_eq!((t(&nb), shown(&nb, &list, "D6")), (1..5, "43,06 €".into()));

    // A running total goes on row by row, and those above stay the same.
    let page = nb.add_page(PageTemplate::Blank);
    let run = add(&mut nb, &page, 4, 2, "Saldo");
    fill(&mut nb, &run, &[&["Movimento", "Saldo"], &["10"], &["20"], &["30"]]);
    put(&mut nb, &run, "B2", "=SOMMA(A$2:A2)");
    let (from, to) = (cell(&nb, &run, "B2"), [cell(&nb, &run, "B3"), cell(&nb, &run, "B4")]);
    nb.fill_cells(&run, (&from.0, &from.1), &to.each_ref().map(|c| (&*c.0, &*c.1)));
    nb.insert_lines(&run, AxisKind::Row, None, 1);
    put(&mut nb, &run, "A5", "40");
    assert_eq!(["B2", "B3", "B4", "B5"].map(|c| shown(&nb, &run, c)), ["10", "30", "60", "100"]);
    // Parts of the whole, also in the last row.
    let share = add(&mut nb, &page, 3, 2, "Quote");
    fill(&mut nb, &share, &[&["a", "b"], &["1"], &["3", "=A3/SOMMA(A$2:A$3)"]]);
    nb.insert_lines(&share, AxisKind::Row, None, 1);
    put(&mut nb, &share, "A4", "4");
    assert_eq!(shown(&nb, &share, "B3"), "0,375");
}

fn bring(from: &Path, to: &Path, device: &str) {
    let log = format!("ops/{device}.jsonl");
    if from.join(&log).exists() {
        fs::copy(from.join(&log), to.join(&log)).unwrap();
    }
}

/// The same notebook on two devices.
fn two(temp: &Temp, make: impl FnOnce(&mut Notebook)) -> [Notebook; 2] {
    let dirs = [temp.0.join("a"), temp.0.join("b")];
    let mut a = temp.notebook("a", "aaaa");
    make(&mut a);
    a.flush().unwrap();
    fs::create_dir_all(dirs[1].join("ops")).unwrap();
    fs::copy(dirs[0].join("manifest.json"), dirs[1].join("manifest.json")).unwrap();
    bring(&dirs[0], &dirs[1], "aaaa");
    let b = Notebook::open(&dirs[1], "bbbb").unwrap();
    [a, b]
}

fn sync(temp: &Temp, nbs: &mut [Notebook; 2]) {
    nbs.iter_mut().for_each(|nb| nb.flush().unwrap());
    bring(&temp.0.join("a"), &temp.0.join("b"), "aaaa");
    bring(&temp.0.join("b"), &temp.0.join("a"), "bbbb");
    for nb in nbs.iter_mut() {
        nb.reload().unwrap();
    }
}

#[test]
fn two_devices_write_in_the_same_table() {
    let temp = Temp::new("two");
    let mut list = String::new();
    let mut nbs = two(&temp, |nb| list = materials(nb));
    let [a, b] = &mut nbs;
    // Both add a row at the end, one changes a price, the other a quantity and the name.
    for (nb, piece, price) in [(&mut *a, "Dado", "1"), (&mut *b, "Rondella", "2")] {
        nb.insert_lines(&list, AxisKind::Row, None, 1);
        fill(nb, &list, &[&[], &[], &[], &[], &[piece, "10", price]]);
    }
    put(a, &list, "C2", "8 €");
    put(b, &list, "B2", "5");
    b.rename_table(&list, "Distinta");
    // One deletes a row where the other writes.
    let screws = row(a, &list, 3);
    a.delete_lines(&list, AxisKind::Row, &[&screws]);
    put(b, &list, "B3", "100");
    sync(&temp, &mut nbs);
    let [a, b] = &nbs;
    assert_eq!(all(a), all(b));
    // 5 × 8, 0.30, 10 × 1, 10 × 2.
    assert_eq!(shown(a, &list, "D6"), "70,30 €");
    assert_eq!(a.document().tables.name_of(&list).as_deref(), Some("Distinta"));

    // Two tables get the same name: formulas know which one they mean.
    let mut nbs = nbs;
    let pages = nbs[0].page_ids();
    let made: Vec<String> = nbs.iter_mut().map(|nb| add(nb, &pages[0], 1, 1, "Nota")).collect();
    for (nb, (t, text)) in nbs.iter_mut().zip([(&made[0], "1"), (&made[1], "2")]) {
        put(nb, t, "A1", text);
    }
    sync(&temp, &mut nbs);
    let names: Vec<String> = nbs[0].document().tables.names().into_iter().map(|(_, n)| n).collect();
    assert_eq!(names, ["Distinta", "Nota", "Nota (2)"]);
    let sum = add(&mut nbs[0], &pages[0], 1, 1, "Somma");
    put(&mut nbs[0], &sum, "A1", "=Nota!A1*10+'nota (2)'!A1");
    assert_eq!(shown(&nbs[0], &sum, "A1"), "12");
}

#[test]
fn a_table_is_moved_while_another_device_writes_in_it() {
    let temp = Temp::new("moved");
    let (mut list, mut sum) = (String::new(), String::new());
    let mut nbs = two(&temp, |nb| {
        list = materials(nb);
        let page = nb.add_page(PageTemplate::Blank);
        sum = add(nb, &page, 1, 1, "Conti");
        put(nb, &sum, "A1", "=Materiali!D5*2");
    });
    let [a, b] = &mut nbs;
    let frame = |nb: &Notebook, t: &str| nb.tables(None, &Locale::default()).into_iter().find(|v| v.id == t).unwrap().frame;
    let (from, page) = (frame(a, &list), a.page_ids()[0].clone());
    assert!(a.select_table(&list));
    a.set_selection_transform(Affine { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 25.0, ty: -10.0 });
    assert!(a.commit_selection_transform());
    assert_eq!(shown(a, &sum, "A1"), "66,12 €");
    put(b, &list, "B2", "5");
    sync(&temp, &mut nbs);
    let [a, b] = &mut nbs;
    for nb in [&*a, &*b] {
        let to = frame(nb, &list);
        assert_eq!((to.x, to.y, to.width, to.height), (from.x + 2500, from.y - 1000, from.width, from.height));
        // 5 × 7.35 + 3.36 + 0.30, twice.
        assert_eq!(shown(nb, &sum, "A1"), "80,82 €");
    }
    assert_eq!(all(a), all(b));
    // Only the place goes back.
    assert!(a.undo());
    sync(&temp, &mut nbs);
    assert_eq!((frame(&nbs[1], &list), shown(&nbs[1], &sum, "A1")), (from, "80,82 €".into()));
    assert_eq!(nbs[1].tables(Some(&page), &Locale::default()).len(), 1);
}

/// The same numbers at every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

#[test]
fn any_changes_on_two_devices_end_up_the_same() {
    for seed in 1..=25u64 {
        let temp = Temp::new(&format!("random-{seed}"));
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9));
        let mut nbs = two(&temp, |nb| {
            materials(nb);
            let page = nb.add_page(PageTemplate::Blank);
            let t = add(nb, &page, 5, 4, "Conti");
            fill(nb, &t, &[&["a"], &["=Materiali!D5", "=A2+1", "=SOMMA(A2:B2)"], &["=SOMMA(Materiali!B2:C3)"]]);
        });
        for step in 0..70 {
            let nb = &mut nbs[dice.roll(2)];
            let ids: Vec<String> = nb.document().tables.shown().map(|t| t.id.clone()).collect();
            if ids.is_empty() {
                nb.undo();
                continue;
            }
            let t = ids[dice.roll(ids.len())].clone();
            let (rows, columns) = { let t = nb.document().tables.get(&t).unwrap(); (t.rows.len(), t.columns.len()) };
            if rows == 0 || columns == 0 {
                nb.insert_lines(&t, if rows == 0 { AxisKind::Row } else { AxisKind::Column }, None, 1);
                continue;
            }
            let mut any = |rows: usize, columns: usize| format!("{}{}", (b'A' + dice.roll(columns) as u8) as char, dice.roll(rows) + 1);
            let (x, y, z) = (any(rows, columns), any(rows, columns), any(rows, columns));
            let (r, c) = cell(nb, &t, &x);
            let axis = [AxisKind::Row, AxisKind::Column][dice.roll(2)];
            let line = if axis == AxisKind::Row { r.clone() } else { c.clone() };
            match dice.roll(16) {
                0..=2 => put(nb, &t, &x, &step.to_string()),
                3 | 4 => put(nb, &t, &x, &format!("={y}+{z}*2")),
                5 | 6 => put(nb, &t, &x, &format!("=SOMMA({y}:{z})")),
                7 => {
                    let name = nb.document().tables.names()[0].1.clone();
                    put(nb, &t, &x, &format!("='{name}'!A1+SOMMA('{name}'!{}:{})", "A2", "A3"));
                }
                8 | 9 => drop(nb.insert_lines(&t, axis, Some((&*line, dice.roll(2) == 0)).filter(|_| dice.roll(3) > 0), 1 + dice.roll(2))),
                10 => _ = nb.delete_lines(&t, axis, &[&line]),
                11 => _ = nb.move_line(&t, axis, &line, dice.roll(6)),
                12 => _ = nb.undo(),
                13 => _ = nb.redo(),
                14 => _ = nb.delete_table(&t) && dice.roll(3) > 0 && nb.undo(),
                _ => sync(&temp, &mut nbs),
            }
        }
        // What was calculated a little at a time is what is calculated at once.
        for (nb, name) in nbs.iter_mut().zip(["a", "b"]) {
            nb.flush().unwrap();
            assert_eq!(all(nb), all(&Notebook::open(&temp.0.join(name), "cccc").unwrap()), "seed {seed}");
        }
        sync(&temp, &mut nbs);
        assert_eq!(all(&nbs[0]), all(&nbs[1]), "seed {seed}");
    }
}

#[test]
fn copies_have_their_own_formulas() {
    let temp = Temp::new("copies");
    let mut nb = temp.notebook("n", "aaaa");
    let list = materials(&mut nb);
    let page = nb.page_ids()[0].clone();
    let sum = add(&mut nb, &page, 2, 1, "Somma");
    put(&mut nb, &sum, "A1", "=Materiali!D5");
    put(&mut nb, &sum, "A2", "=SOMMA(Materiali!D3:D4)");
    // Something deleted is not copied, and does not count.
    let third = row(&nb, &list, 3);
    let gone = nb.insert_lines(&list, AxisKind::Row, Some((&third, false)), 1);
    nb.delete_lines(&list, AxisKind::Row, &[&gone[0]]);

    let copy = nb.duplicate_page(&page).unwrap();
    let ids: Vec<String> = nb.info().pages.iter().find(|p| p.id == copy).unwrap().tables.clone();
    let names: Vec<String> = ids.iter().map(|t| nb.document().tables.name_of(t).unwrap()).collect();
    assert_eq!(names, ["Materiali 2", "Somma 2"]);
    assert_eq!((input(&nb, &ids[1], "A1"), input(&nb, &ids[1], "A2")), ("='Materiali 2'!D5".into(), "=SOMMA('Materiali 2'!D3:D4)".into()));
    put(&mut nb, &ids[0], "B2", "0");
    nb.insert_lines(&ids[0], AxisKind::Row, None, 1);
    assert_eq!((shown(&nb, &ids[1], "A1"), shown(&nb, &sum, "A1")), ("3,66 €".into(), "33,06 €".into()));
    assert!((0..3).all(|_| nb.undo()));
    assert_eq!(nb.tables(None, &Locale::default()).len(), 2);

    // Alone, it still reads the table it came from; in another notebook that is not there.
    let around = |nb: &Notebook, t: &str| {
        let f = nb.tables(None, &Locale::default()).into_iter().find(|v| v.id == t).unwrap().frame;
        (f.x as f32 / 100.0 + 2.0, f.y as f32 / 100.0 + 2.0)
    };
    let everything = [(0.0, 0.0), (2000.0, 0.0), (2000.0, 2000.0), (0.0, 2000.0)];
    assert_eq!(nb.select_lasso(&page, &everything, false), 2);
    let both = nb.selection_json().unwrap();
    nb.clear_selection();
    assert!(nb.select_at(&page, around(&nb, &sum), 1.0, false));
    assert_eq!(nb.selection_table_ids(), [sum.clone()]);
    let one = nb.selection_json().unwrap();
    assert_eq!(nb.paste_json(&page, &one, (200.0, 500.0)), 1);
    let pasted = nb.selection_table_ids()[0].clone();
    assert_eq!((shown(&nb, &pasted, "A1"), input(&nb, &pasted, "A1")), ("33,06 €".into(), "=Materiali!D5".into()));

    let mut other = temp.notebook("m", "aaaa");
    let there = other.page_ids()[0].clone();
    assert_eq!((other.paste_json(&there, &one, (200.0, 200.0)), other.paste_json(&there, &both, (200.0, 400.0))), (1, 2));
    let shows: Vec<String> = other.info().pages[0].tables.iter().map(|t| shown(&other, t, "A1")).collect();
    assert_eq!(shows, ["#RIF!", "Pezzo", "33,06 €"]);
}

#[test]
fn a_table_cut_and_pasted_on_another_page_is_still_read() {
    let temp = Temp::new("cut");
    let mut nb = temp.notebook("n", "aaaa");
    let list = materials(&mut nb);
    // Its lines are not in the order they were made.
    let gone = nb.insert_lines(&list, AxisKind::Row, Some((&row(&nb, &list, 2), false)), 1);
    nb.delete_lines(&list, AxisKind::Row, &[&gone[0]]);
    let (first, second) = (nb.page_ids()[0].clone(), nb.add_page(PageTemplate::Blank));
    let sum = add(&mut nb, &first, 4, 1, "Conti");
    for (at, text) in [("A1", "=Materiali!D5"), ("A2", "=SOMMA(Materiali!D2:D4)"), ("A3", "=SOMMA(Materiali!D:D)"), ("A4", "=Materiali!$D$5*2")] {
        put(&mut nb, &sum, at, text);
    }
    let see = |nb: &Notebook| ["A1", "A2", "A3", "A4"].map(|a| shown(nb, &sum, a));
    let before = see(&nb);
    assert!(nb.select_table(&list));
    let json = nb.selection_json().unwrap();
    // A copy is another table, and nothing reads it.
    nb.paste_json(&second, &json, (0.0, 0.0));
    let copy = nb.selection_table_ids()[0].clone();
    assert_eq!((nb.document().tables.readers_of(&[&copy]), nb.document().tables.readers_of(&[&list])), (0, 4));
    assert!(nb.delete_table(&copy));
    // Cut.
    assert!(nb.delete_table(&list));
    assert_eq!(see(&nb), ["#RIF!", "#RIF!", "#RIF!", "#RIF!"]);
    assert_eq!(nb.paste_json(&second, &json, (0.0, 0.0)), 1);
    let new = nb.selection_table_ids()[0].clone();
    assert_eq!((see(&nb), input(&nb, &sum, "A2")), (before.clone(), "=SOMMA(Materiali!D2:D4)".into()));
    assert_eq!(nb.tables(Some(&second), &Locale::default())[0].name, "Materiali");
    put(&mut nb, &new, "B2", "10");
    assert_ne!(see(&nb), before);
    assert!(nb.undo());
    // Pasting is one step, and cutting another.
    assert!(nb.undo());
    assert_eq!(see(&nb)[0], "#RIF!");
    assert!(nb.undo());
    assert_eq!(see(&nb), before);
    nb.flush().unwrap();
    assert_eq!(all(&Notebook::open(&temp.0.join("n"), "bbbb").unwrap()), all(&nb));
}

/// A line from a point to another, as shown on the page.
fn draw(nb: &mut Notebook, page: &str, from: (f32, f32), to: (f32, f32)) {
    assert!(nb.begin_stroke(page, StrokeStyle::new(Tool::Pen, notation_core::Color(0xff), 2.0)));
    for i in 0..=20 {
        let k = i as f32 / 20.0;
        nb.add_samples(&[RawSample { x: from.0 + (to.0 - from.0) * k, y: from.1 + (to.1 - from.1) * k, pressure: 0.4, altitude: 1.0, azimuth: 0.0, timestamp: i as f64 * 0.01 }]);
    }
    nb.end_stroke();
}

/// The strokes that are seen, by where they start, from the top.
fn starts(nb: &Notebook) -> Vec<(i32, i32)> {
    let d = nb.document();
    let mut out: Vec<(i32, i32)> = d.visible_pages().flat_map(|p| d.page_strokes(p)).map(|s| (s.points[0].x.round() as i32, s.points[0].y.round() as i32)).collect();
    out.sort_by_key(|p| (p.1, p.0));
    out
}

fn corner_of(nb: &Notebook, table: &str) -> (i32, i32) {
    let t = nb.tables(None, &Locale::default()).into_iter().find(|t| t.id == table).unwrap();
    (t.frame.x, t.frame.y)
}

#[test]
fn ink_on_a_table_goes_with_it() {
    let temp = Temp::new("ink");
    let mut nb = temp.notebook("n", "aaaa");
    let page = nb.page_ids()[0].clone();
    // 400 wide and 96 high, from (40, 60).
    let t = add(&mut nb, &page, 4, 4, "Costi");
    assert!(!nb.select_ink_of_table(&t));
    draw(&mut nb, &page, (60.0, 100.0), (200.0, 110.0)); // on it
    draw(&mut nb, &page, (50.0, 50.0), (90.0, 50.0)); // on its name
    draw(&mut nb, &page, (400.0, 120.0), (600.0, 120.0)); // only starts there
    draw(&mut nb, &page, (100.0, 158.0), (300.0, 158.0)); // under it
    let before = starts(&nb);
    let steps = |nb: &mut Notebook| {
        let mut n = 0;
        while nb.undo() {
            n += 1;
        }
        for _ in 0..n {
            nb.redo();
        }
        n
    };
    let n = steps(&mut nb);
    assert!(nb.select_table_with_ink(&t));
    nb.set_selection_transform(Affine::translation(10.0, 200.0));
    assert!(nb.commit_selection_transform());
    assert_eq!((starts(&nb), corner_of(&nb, &t)), (vec![(400, 120), (100, 158), (60, 250), (70, 300)], (5000, 26000)));
    assert_eq!(steps(&mut nb), n + 1);
    assert!(nb.undo());
    assert_eq!((starts(&nb), corner_of(&nb, &t)), (before, (4000, 6000)));

    // Cut and pasted on another page it takes them along.
    let second = nb.add_page(PageTemplate::Blank);
    assert!(nb.select_table_with_ink(&t));
    let json = nb.selection_json().unwrap();
    assert!(nb.delete_selection());
    assert_eq!(starts(&nb).len(), 2);
    assert_eq!(nb.paste_json(&second, &json, (300.0, 300.0)), 3);
    let on = |nb: &Notebook, p: &str| { let d = nb.document(); d.page_strokes(d.page(p).unwrap()).count() };
    assert_eq!((on(&nb, &page), on(&nb, &second)), (2, 2));
}

#[test]
fn tables_under_one_that_grows_make_room() {
    let temp = Temp::new("room");
    let mut nb = temp.notebook("n", "aaaa");
    let page = nb.page_ids()[0].clone();
    let at = |nb: &mut Notebook, x: f32, y: f32, width: f32, name: &str| nb.add_table(&page, (x, y), width, 3, 2, name).unwrap();
    // 72 high each, with 22 for the name.
    let a = at(&mut nb, 40.0, 60.0, 200.0, "A"); // to 132
    let b = at(&mut nb, 100.0, 194.0, 200.0, "B"); // 40 under A
    let c = at(&mut nb, 260.0, 300.0, 100.0, "C"); // 12 under B, not under A
    let side = at(&mut nb, 400.0, 150.0, 100.0, "D");
    let over = at(&mut nb, 60.0, 100.0, 100.0, "E"); // put over A by hand
    draw(&mut nb, &page, (110.0, 220.0), (180.0, 225.0));
    let see = |nb: &Notebook| [&b, &c, &side, &over].map(|t| corner_of(nb, t).1 / 100);
    let start = all(&nb);
    // What is far enough stays; then it keeps some distance, or the one it had if that is less.
    assert_eq!(nb.insert_lines(&a, AxisKind::Row, None, 1).len(), 1);
    assert_eq!((see(&nb), starts(&nb)), ([208, 314, 150, 100], vec![(110, 234)]));
    assert!(nb.set_line_sizes(&a, AxisKind::Row, &[("1", 3400), ("2", 3400)]));
    assert_eq!((see(&nb), starts(&nb)), ([228, 334, 150, 100], vec![(110, 254)]));
    // Smaller again, nothing comes back up.
    assert!(nb.set_line_sizes(&a, AxisKind::Row, &[("1", 2400), ("2", 2400)]));
    assert_eq!(see(&nb), [228, 334, 150, 100]);
    // One step each.
    for _ in 0..3 {
        assert!(nb.undo());
    }
    assert_eq!((all(&nb), starts(&nb)), (start, vec![(110, 220)]));
    // Wider ones push nothing, and neither do those moved by hand.
    assert!(nb.set_line_size(&a, AxisKind::Column, "0", 30000));
    assert!(nb.select_table(&a));
    nb.set_selection_transform(Affine::translation(0.0, 100.0));
    assert!(nb.commit_selection_transform());
    assert_eq!(see(&nb), [194, 300, 150, 100]);
    assert!(nb.undo() && nb.undo());

    // To the end of the page and not out of it.
    let height = nb.document().page(&page).unwrap().shown_paper().height;
    let room = nb.table_room(&a);
    assert!((room - (height - 372.0 + 10.0)).abs() < 0.05, "{room} {height}");
    let state = all(&nb);
    let many = (room / 24.0) as usize;
    assert!(nb.insert_lines(&a, AxisKind::Row, None, many + 1).is_empty());
    assert!(!nb.set_line_size(&a, AxisKind::Row, "1", 2400 + (room * 100.0) as i32 + 5));
    assert_eq!(all(&nb), state);
    assert_eq!(nb.insert_lines(&a, AxisKind::Row, None, many).len(), many);
    let lowest = nb.tables(Some(&page), &Locale::default()).iter().map(|t| t.frame.y as f32 / 100.0 + t.rows.iter().map(|r| r.size as f32 / 100.0).sum::<f32>()).fold(0.0, f32::max);
    assert!(lowest <= height + 0.01, "{lowest}");
}

#[test]
fn two_devices_agree_on_tables_that_made_room() {
    let temp = Temp::new("room-two");
    let mut one = temp.notebook("n", "aaaa");
    let page = one.page_ids()[0].clone();
    let a = one.add_table(&page, (40.0, 60.0), 200.0, 3, 2, "A").unwrap();
    let b = one.add_table(&page, (40.0, 160.0), 200.0, 3, 2, "B").unwrap();
    draw(&mut one, &page, (50.0, 180.0), (120.0, 190.0));
    one.flush().unwrap();
    let mut two = Notebook::open(&temp.0.join("n"), "bbbb").unwrap();
    // Rows on one; on the other a cell of the table under it, and rows too.
    one.insert_lines(&a, AxisKind::Row, None, 2);
    put(&mut two, &b, "A2", "5");
    two.insert_lines(&a, AxisKind::Row, None, 1);
    one.flush().unwrap();
    two.flush().unwrap();
    one.reload().unwrap();
    two.reload().unwrap();
    assert_eq!(all(&one), all(&two));
    assert_eq!(starts(&one), starts(&two));
    assert_eq!(shown(&one, &b, "A2"), "5");
}

#[test]
fn cells_are_copied_and_cut() {
    let temp = Temp::new("cells");
    let mut nb = temp.notebook("n", "aaaa");
    let page = nb.page_ids()[0].clone();
    let (a, b) = (add(&mut nb, &page, 4, 3, "Uno"), add(&mut nb, &page, 2, 2, "Due"));
    fill(&mut nb, &a, &[&["Pezzi", "Prezzo", "Totale"], &["2", "3 €", "=A2*B2"], &["4", "5 €", "=A3*B3"], &["", "", "=A$2+Due!A2"]]);
    put(&mut nb, &b, "A2", "7");
    put(&mut nb, &b, "B1", "=Uno!C2");
    let copy = |nb: &Notebook, t: &str, from: &str, to: &str| {
        let ((r1, c1), (r2, c2)) = (cell(nb, t, from), cell(nb, t, to));
        let table = nb.document().tables.get(t).unwrap();
        let ids = |axis: &notation_core::sheet::Axis, a: &str, b: &str| {
            let all: Vec<String> = axis.visible().map(|l| l.id.clone()).collect();
            all[axis.place_of(a).unwrap()..=axis.place_of(b).unwrap()].to_vec()
        };
        let (rows, columns) = (ids(&table.rows, &r1, &r2), ids(&table.columns, &c1, &c2));
        nb.copy_cells(t, &rows.iter().map(|s| &**s).collect::<Vec<_>>(), &columns.iter().map(|s| &**s).collect::<Vec<_>>()).unwrap()
    };
    let paste = |nb: &mut Notebook, t: &str, at: &str, json: &str, is_cut: bool| {
        let (r, c) = cell(nb, t, at);
        nb.paste_cells(t, (&r, &c), json, is_cut)
    };
    // A row in the next: its formula follows. In another table too, which grows.
    let json = copy(&nb, &a, "A2", "C2");
    assert!(paste(&mut nb, &a, "A3", &json, false));
    assert_eq!((input(&nb, &a, "C3"), shown(&nb, &a, "C3")), ("=A3*B3".into(), "6,00 €".into()));
    assert!(nb.undo());
    assert_eq!(shown(&nb, &a, "C3"), "20,00 €");
    assert!(paste(&mut nb, &b, "A2", &json, false));
    assert_eq!((input(&nb, &b, "C2"), shown(&nb, &b, "C2")), ("=A2*B2".into(), "6,00 €".into()));
    assert!(nb.undo());
    assert_eq!(nb.document().tables.get(&b).unwrap().columns.len(), 2);
    // What reads another table moves there as in this one; `$` stays.
    let json = copy(&nb, &a, "C4", "C4");
    assert!(paste(&mut nb, &a, "B4", &json, false));
    assert_eq!(input(&nb, &a, "B4"), "=#RIF!+#RIF!");
    assert!(nb.undo());
    // Cut: what it reads and what reads it are the same as before.
    let json = copy(&nb, &a, "A2", "C2");
    let ids: Vec<(String, String)> = ["A2", "B2", "C2"].map(|p| cell(&nb, &a, p)).to_vec();
    nb.begin_group();
    let empty: Vec<((&str, &str), &str)> = ids.iter().map(|(r, c)| ((&**r, &**c), "")).collect();
    nb.set_cells(&a, &empty, &Locale::default());
    nb.end_group();
    assert_eq!(shown(&nb, &b, "B1"), "0");
    let far = add(&mut nb, &page, 3, 3, "Tre");
    assert!(paste(&mut nb, &far, "A2", &json, true));
    assert_eq!((input(&nb, &far, "C2"), shown(&nb, &far, "C2")), ("=A2*B2".into(), "6,00 €".into()));
    assert_eq!((input(&nb, &b, "B1"), shown(&nb, &b, "B1")), ("=Tre!C2".into(), "6,00 €".into()));
    assert_eq!(input(&nb, &a, "C4"), "=Tre!A$2+Due!A2");
}

#[test]
fn tables_move_with_the_lasso_and_turn_with_the_page() {
    let temp = Temp::new("place");
    let mut nb = temp.notebook("n", "aaaa");
    let page = nb.page_ids()[0].clone();
    let t = add(&mut nb, &page, 3, 4, "T");
    let frame = |nb: &Notebook| nb.tables(None, &Locale::default())[0].frame;
    let first = frame(&nb);
    assert_eq!((first.x, first.y, first.width, first.height, first.angle), (4000, 6000, 40000, 7200, 0));
    assert!(nb.select_at(&page, (100.0, 70.0), 2.0, false));
    nb.set_selection_transform(Affine { a: 1.5, b: 0.0, c: 0.0, d: 1.5, tx: -30.0, ty: 10.0 });
    assert!(nb.commit_selection_transform());
    let large = frame(&nb);
    assert_eq!((large.x, large.y, large.width, large.height), (3000, 10000, 60000, 10800));
    assert!(nb.undo());
    assert_eq!(frame(&nb), first);
    assert!(nb.rotate_page(&page, 1, false));
    assert_eq!(frame(&nb).angle, 9000);
    let new = nb.add_table(&page, (50.0, 50.0), 200.0, 1, 1, "Dritta").unwrap();
    assert_eq!(nb.tables(Some(&page), &Locale::default())[1].frame.angle, 0);
    assert!(nb.rotate_page(&page, 3, false));
    assert_eq!(frame(&nb), first);
    // The lasso takes it with the ink, in one step.
    nb.begin_stroke(&page, StrokeStyle::new(Tool::Pen, notation_core::Color(0xff), 2.0));
    nb.add_samples(&[10.0, 40.0, 90.0].map(|x| RawSample { x, y: 65.0, pressure: 0.3, altitude: 1.0, azimuth: 0.0, timestamp: x as f64 }));
    nb.end_stroke().unwrap();
    nb.delete_table(&new);
    assert_eq!(nb.select_lasso(&page, &[(0.0, 0.0), (600.0, 0.0), (600.0, 300.0), (0.0, 300.0)], false), 2);
    assert!(nb.delete_selection());
    assert!(nb.document().tables.get(&t).is_none());
    assert!(nb.undo());
    assert!(nb.document().tables.get(&t).is_some());
}

/// Operations as versions without tables read them.
#[derive(serde::Deserialize)]
struct OldOp {
    lamport: u64,
    changes: Vec<serde_json::Value>,
}

#[test]
fn versions_without_tables_miss_nothing_else() {
    let temp = Temp::new("old");
    let mut nb = temp.notebook("n", "aaaa");
    let page = nb.page_ids()[0].clone();
    materials(&mut nb);
    let copy = nb.duplicate_page(&page).unwrap();
    let last = nb.info().modified;
    nb.flush().unwrap();
    let log = fs::read_to_string(temp.0.join("n/ops/aaaa.jsonl")).unwrap();
    let ops: Vec<OldOp> = log.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    // They see every operation, so theirs come after, and nothing they do not know in them.
    assert!(ops.windows(2).all(|w| w[0].lamport + 1 == w[1].lamport));
    let types: Vec<&str> = ops.iter().flat_map(|o| &o.changes).map(|c| c["type"].as_str().unwrap()).collect();
    assert_eq!(types, ["setTitle", "addPage", "addPage"]);
    assert!(ops.last().unwrap().changes[0]["page"] == copy.as_str() && last > 0);

    // What an old version wrote meanwhile, and a newer one, with tables that fold.
    let old = r#"{"lamport":900,"device":"dddd","time":1,"changes":[{"type":"setTitle","title":"Old"}]}"#;
    let new = r#"{"lamport":901,"device":"dddd","time":1,"changes":[],"tables":[{"type":"foldTable","table":"x"},{"type":"setTableSize","table":"TABLE","size":900}]}"#;
    let id = nb.document().tables.shown().next().unwrap().id.clone();
    fs::write(temp.0.join("n/ops/dddd.jsonl"), format!("{old}\n{}\n", new.replace("TABLE", &id))).unwrap();
    assert!(nb.reload().unwrap());
    assert_eq!((nb.info().title.as_str(), nb.tables(None, &Locale::default())[0].size), ("Old", 900));
    // Damaged tables are read as far as they go.
    let odd = r##"{"lamport":950,"device":"eeee","time":1,"changes":[],"tables":[{"type":"addTable","table":{"id":"odd","page":"PAGE","x":0,"y":0,"name":"Odd","size":1200,"rows":[{"id":"r","at":"a","size":-5},{"id":"r","at":"b","size":1}],"columns":[{"id":"c","at":"","size":2000000000},{"id":"d","at":"","size":2000000000}],"cells":[{"row":"r","column":"c","content":{"number":"x"}},{"row":"r","column":"d","content":{"formula":"SUM([|c|r],[nowhere|c|r],FUTURE(1))"}},{"row":"?","column":"c","content":{"number":"1"}}]}}]}"##;
    fs::write(temp.0.join("n/ops/eeee.jsonl"), odd.replace("PAGE", &page) + "\n").unwrap();
    assert!(nb.reload().unwrap());
    assert_eq!((shown(&nb, "odd", "A1"), shown(&nb, "odd", "B1")), ("#ERRORE!".into(), "#NOME?".into()));
    nb.insert_lines("odd", AxisKind::Column, None, 1);
    assert_eq!(nb.document().tables.get("odd").unwrap().columns.len(), 3);
}

#[test]
fn tables_of_secure_notebooks_are_encrypted() {
    let temp = Temp::new("secure");
    let mut nb = temp.notebook("n", "aaaa");
    materials(&mut nb);
    nb.flush().unwrap();
    let vault = vault::create("a password").unwrap();
    let (from, into, back) = (temp.0.join("n"), temp.0.join("s"), temp.0.join("p"));
    vault::protect(&from, &into, "s", &vault).unwrap();
    let mut secure = Notebook::open(&into, "aaaa").unwrap();
    assert_eq!(all(&secure), all(&nb));
    let t = secure.document().tables.shown().next().unwrap().id.clone();
    put(&mut secure, &t, "A2", "Titanio");
    secure.flush().unwrap();
    let log = fs::read_to_string(into.join("ops/aaaa.jsonl")).unwrap();
    assert!(["Titanio", "Profilato", "addTable", "tables"].iter().all(|w| !log.contains(w)));
    vault::unprotect(&into, &back, "p").unwrap();
    assert_eq!(all(&Notebook::open(&back, "aaaa").unwrap()), all(&secure));
}

#[test]
fn limits() {
    let temp = Temp::new("limits");
    let mut nb = temp.notebook("n", "aaaa");
    let page = nb.page_ids()[0].clone();
    for (rows, columns, name) in [(0, 1, "a"), (MAX_ROWS + 1, 1, "a"), (1, MAX_COLUMNS + 1, "a"), (1, 1, "  ")] {
        assert!(nb.add_table(&page, (0.0, 0.0), 100.0, rows, columns, name).is_none());
    }
    let t = add(&mut nb, &page, MAX_ROWS, 2, &"nome ".repeat(50));
    assert!(nb.document().tables.name_of(&t).unwrap().chars().count() <= MAX_NAME);
    assert!(nb.insert_lines(&t, AxisKind::Row, None, 1).is_empty());
    let (r, c) = cell(&nb, &t, "A1");
    assert!(!nb.set_cell(&t, (&r, &c), &"x".repeat(MAX_TEXT + 1), &Locale::default()));
    assert!(!nb.set_cell(&t, ("nowhere", &c), "1", &Locale::default()));
    assert!(nb.set_cell(&t, (&r, &c), &format!("={}1", "1+".repeat(MAX_FORMULA)), &Locale::italian()));
    assert_eq!(shown(&nb, &t, "A1"), "#ERRORE!");
}

/// Times are generous: they are for what grows too fast, not for a slow machine.
#[test]
fn large_tables_are_quick() {
    let temp = Temp::new("large");
    let mut nb = temp.notebook("n", "aaaa");
    let page = nb.page_ids()[0].clone();
    let t = add(&mut nb, &page, MAX_ROWS, 10, "Grande");
    let ids = |axis| nb.document().tables.get(&t).unwrap().axis(axis).visible().map(|l| l.id.clone()).collect::<Vec<String>>();
    let (rows, columns) = (ids(AxisKind::Row), ids(AxisKind::Column));
    let en = Locale::default();
    let numbers: Vec<((&str, &str), String)> = rows[1..].iter().enumerate().flat_map(|(i, r)| columns[..5].iter().map(move |c| ((&**r, &**c), (i % 97).to_string()))).collect();
    let start = Instant::now();
    nb.set_cells(&t, &numbers.iter().map(|(c, n)| (*c, &**n)).collect::<Vec<_>>(), &en);
    // A sum of each row, one that goes on from the row before, and one of all until there.
    for (column, formula) in [(5, "=SUM(A2:E2)*1.5"), (6, "=G1+F2"), (7, "=SUM(F$2:F2)")] {
        nb.set_cell(&t, (&rows[1], &columns[column]), formula, &en);
        let to: Vec<(&str, &str)> = rows[2..].iter().map(|r| (&**r, &*columns[column])).collect();
        assert!(nb.fill_cells(&t, (&rows[1], &columns[column]), &to));
    }
    let made = start.elapsed();
    nb.flush().unwrap();

    let start = Instant::now();
    let mut again = Notebook::open(&temp.0.join("n"), "aaaa").unwrap();
    let opened = start.elapsed();
    assert_eq!(all(&again), all(&nb));

    // The first number: everything below depends on it. The last: nearly nothing does.
    let start = Instant::now();
    again.set_cell(&t, (&rows[1], &columns[0]), "1000", &en);
    let first = start.elapsed();
    let start = Instant::now();
    again.set_cell(&t, (&rows[MAX_ROWS - 1], &columns[0]), "1000", &en);
    let last = start.elapsed();
    let start = Instant::now();
    let view = again.tables(None, &en);
    let drawn = start.elapsed();
    let text = |c: usize| view[0].cells.iter().find(|x| x.row == MAX_ROWS - 1 && x.column == c).unwrap().text.clone();
    assert_eq!(text(6), text(7));
    let size = fs::metadata(temp.0.join("n/ops/aaaa.jsonl")).unwrap().len() / 1024;
    println!("5000 numbers, 3000 formulas: made {made:?}, opened {opened:?}, first cell {first:?}, last cell {last:?}, listed {drawn:?}, {size} KB");
    assert!(made < Duration::from_secs(20) && opened < Duration::from_secs(5) && first < Duration::from_secs(5) && last < Duration::from_secs(1));
}
