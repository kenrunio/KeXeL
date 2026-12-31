//! Functions that Google Sheets has, alongside Excel's own of the same kind.
use engine::*;

fn book() -> (Book, u32) { let mut b = Book::empty(); let s = b.new_sheet("S"); (b, s) }
fn set(b: &mut Book, s: u32, a: &str, t: &str) { let (r, c) = parse_a1(a).unwrap(); b.enter(s, r, c, t).unwrap() }
fn show(b: &Book, s: u32, a: &str) -> String { let (r, c) = parse_a1(a).unwrap(); match b.get(s, r, c) { Val::Err(e) => e.text().into(), v => engine::eval::text(&v).unwrap().to_string() } }
fn one(t: &str) -> String { let (mut b, s) = book(); set(&mut b, s, "A1", t); show(&b, s, "A1") }

#[test] fn regular_expressions() {
    assert_eq!(one(r#"=REGEXTEST("Order 1234","\d{4}")"#), "TRUE"); assert_eq!(one(r#"=REGEXTEST("abc","B")"#), "FALSE"); assert_eq!(one(r#"=REGEXTEST("abc","B",1)"#), "TRUE");
    assert_eq!(one(r#"=REGEXMATCH("robin@example.com","@.+\.com$")"#), "TRUE");
    assert_eq!(one(r#"=REGEXEXTRACT("Tel 052-123 4567","\d{3}-\d{3}")"#), "052-123"); assert_eq!(one(r#"=REGEXEXTRACT("abc","\d")"#), "#N/A"); assert_eq!(one(r#"=REGEXEXTRACT("abc","(")"#), "#VALUE!");
    assert_eq!(one(r#"=REGEXREPLACE("2026-12-29","(\d+)-(\d+)-(\d+)","$3/$2/$1")"#), "29/12/2026"); assert_eq!(one(r#"=REGEXREPLACE("a1b2c3","\d","_",2)"#), "a1b_c3"); assert_eq!(one(r#"=REGEXREPLACE("a1b2c3","\d","")"#), "abc");
    // Every match spills down; a pattern's groups spill across.
    let (mut b, s) = book(); set(&mut b, s, "A1", r#"=REGEXEXTRACT("x=1, y=22, z=333","\d+",1)"#); set(&mut b, s, "B1", r#"=REGEXEXTRACT("Green, Robin","(\w+), (\w+)",2)"#);
    assert_eq!([show(&b, s, "A1"), show(&b, s, "A2"), show(&b, s, "A3")], ["1", "22", "333"]); assert_eq!([show(&b, s, "B1"), show(&b, s, "C1")], ["Green", "Robin"]);
}
#[test] fn split_and_join() {
    let (mut b, s) = book(); set(&mut b, s, "A1", r#"=SPLIT("a, b,,c",", ")"#); assert_eq!([show(&b, s, "A1"), show(&b, s, "B1"), show(&b, s, "C1"), show(&b, s, "D1")], ["a", "b", "c", ""]);
    set(&mut b, s, "A2", r#"=SPLIT("1-2-3","-")"#); assert_eq!(show(&b, s, "C2"), "3"); set(&mut b, s, "A3", "=SUM(A2:C2)"); assert_eq!(show(&b, s, "A3"), "6");
    set(&mut b, s, "A4", r#"=SPLIT("a--b","--",FALSE)"#); assert_eq!([show(&b, s, "A4"), show(&b, s, "B4")], ["a", "b"]);
    set(&mut b, s, "A5", r#"=JOIN("+",A2:C2,"x")"#); assert_eq!(show(&b, s, "A5"), "1+2+3+x");
}
#[test] fn query_on_the_sheet() {
    let (mut b, s) = book(); for (a, t) in [("B1", "Region"), ("C1", "Sales"), ("B2", "North"), ("C2", "100"), ("B3", "South"), ("C3", "250"), ("B4", "North"), ("C4", "50")] { set(&mut b, s, a, t) }
    set(&mut b, s, "E1", r#"=QUERY(B1:C4,"select B, sum(C) group by B order by B",1)"#);
    assert_eq!([show(&b, s, "E1"), show(&b, s, "F1"), show(&b, s, "E2"), show(&b, s, "F2"), show(&b, s, "E3"), show(&b, s, "F3")], ["Region", "sum Sales", "North", "150", "South", "250"]);
    // It follows the table: a change below updates the totals.
    set(&mut b, s, "C4", "70"); assert_eq!(show(&b, s, "F2"), "170");
}
#[test] fn a_name_holding_a_lambda_is_a_function() {
    let (mut b, s) = book(); b.define("TAX", "=LAMBDA(x,rate,x*rate)", s).unwrap(); set(&mut b, s, "A1", "100"); set(&mut b, s, "B1", "=TAX(A1,0.17)"); assert_eq!(show(&b, s, "B1"), "17");
}
#[test] fn a_named_function_cannot_take_a_built_in_name() { let (mut b, s) = book(); assert!(b.define("Sum", "=LAMBDA(x,x)", s).is_err()); }
