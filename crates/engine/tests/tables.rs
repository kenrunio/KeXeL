//! Tables: formulas call their columns by name, and follow the table as it grows.
use engine::store::Table;
use engine::*;

fn num(b: &Book, r: u32, c: u32) -> f64 { match b.get(0, r, c) { Val::Num(x) => x, v => panic!("not a number at {r},{c}: {v:?}") } }
fn sales() -> Book {
    let mut b = Book::new();
    for (r, c, x) in [(0, 0, "Item"), (0, 1, "Amount"), (0, 2, "Twice"), (1, 0, "Pens"), (1, 1, "10"), (2, 0, "Ink"), (2, 1, "20"), (3, 0, "Paper"), (3, 1, "30")] { b.enter(0, r, c, x).unwrap(); }
    b.sheet_mut(0).tables.push(Table { name: "Sales".into(), area: Rect::new(0, 0, 0, 3, 2), head: true, totals: false, style: "TableStyleMedium2".into(), stripes: true, cols: vec![] }); b.tables_changed(); b
}
#[test]
fn a_formula_calls_a_table_column_by_name() {
    let mut b = sales(); assert_eq!(b.sheet(0).unwrap().tables[0].cols, ["Item", "Amount", "Twice"]);
    b.enter(0, 0, 5, "=SUM(Sales[Amount])").unwrap(); assert_eq!(num(&b, 0, 5), 60.0);
    b.enter(0, 1, 5, "=ROWS(Sales)").unwrap(); assert_eq!(num(&b, 1, 5), 3.0);
    b.enter(0, 2, 5, "=COUNTA(Sales[#Headers])").unwrap(); assert_eq!(num(&b, 2, 5), 3.0);
    b.enter(0, 3, 5, "=SUM(Sales[[#All],[Amount]])").unwrap(); assert_eq!(num(&b, 3, 5), 60.0);
    b.enter(0, 4, 5, "=COUNTA(Sales[[Item]:[Amount]])").unwrap(); assert_eq!(num(&b, 4, 5), 6.0);
    // Beside the table, the row is this row's.
    b.enter(0, 2, 6, "=Sales[@Amount]+1").unwrap(); assert_eq!(num(&b, 2, 6), 21.0);
    b.enter(0, 5, 5, "=SUM(Sales[Nothing])").unwrap(); assert!(matches!(b.get(0, 5, 5), Val::Err(E::Name)));
}
#[test]
fn inside_the_table_the_column_alone_is_enough() {
    let mut b = sales(); for r in 1..=3 { b.enter(0, r, 2, "=[@Amount]*2").unwrap(); }
    assert_eq!((num(&b, 1, 2), num(&b, 3, 2)), (20.0, 60.0)); assert_eq!(b.formula(0, 2, 2).unwrap(), "=Sales[@Amount]*2");
    b.enter(0, 1, 1, "11").unwrap(); assert_eq!(num(&b, 1, 2), 22.0);
}
#[test]
fn references_follow_the_table_as_it_grows_and_through_undo() {
    let mut b = sales(); b.enter(0, 0, 5, "=SUM(Sales[Amount])").unwrap();
    b.splice(0, true, 2, 1).unwrap(); b.enter(0, 2, 1, "5").unwrap(); assert_eq!(b.sheet(0).unwrap().tables[0].area, Rect::new(0, 0, 0, 4, 2)); assert_eq!(num(&b, 0, 5), 65.0);
    b.enter(0, 5, 1, "100").unwrap(); assert_eq!(num(&b, 0, 5), 65.0); b.sheet_mut(0).tables[0].area.r1 = 5; b.tables_changed(); assert_eq!(num(&b, 0, 5), 165.0);
    // A heading typed over renames the column.
    b.enter(0, 0, 1, "Sum").unwrap(); b.tables_changed(); assert_eq!(b.sheet(0).unwrap().tables[0].cols[1], "Sum"); b.enter(0, 1, 5, "=SUM(Sales[Sum])").unwrap(); assert_eq!(num(&b, 1, 5), 165.0);
    // Deleting the table's rows takes the table away; the formula then has nothing to read.
    b.splice(0, true, 0, -6).unwrap(); assert!(b.sheet(0).unwrap().tables.is_empty()); assert!(matches!(b.get(0, 0, 5), Val::Empty | Val::Err(_)));
    b.undo(); b.calc_now(); assert_eq!(b.sheet(0).unwrap().tables.len(), 1); assert_eq!(num(&b, 1, 5), 165.0);
}
#[test]
fn a_reference_is_saved_the_way_excel_writes_it() {
    let mut b = sales(); let e = b.parse("=Sales[@Amount]+SUM(Sales[@[Item]:[Amount]])+ROWS(Sales[@])", 1, 2).unwrap();
    assert_eq!(b.print(&e, 1, 2, ast::Style::File), "Sales[[#This Row],[Amount]]+SUM(Sales[[#This Row],[Item]:[Amount]])+ROWS(Sales[#This Row])");
    b.enter(0, 2, 5, "=Sales[[#This Row],[Amount]]").unwrap(); assert_eq!(num(&b, 2, 5), 20.0);
}
