//! Functions Excel 365 has that were missing here.
use engine::*;
fn f(b: &Book, s: u32, t: &str) -> String { match b.try_formula(s, 5, 5, t).unwrap() { Val::Err(e) => e.text().into(), v => engine::eval::text(&v).unwrap().to_string() } }
#[test]
fn excel_365_functions() {
    let mut b = Book::empty(); let s = b.new_sheet("S"); for (i, t) in ["1", "x", "TRUE", "2.5"].iter().enumerate() { b.enter(s, i as u32 / 2, i as u32 % 2, t).unwrap() }
    assert_eq!(f(&b, s, "=ARRAYTOTEXT(A1:B2)"), "1, x, TRUE, 2.5"); assert_eq!(f(&b, s, "=ARRAYTOTEXT(A1:B2,1)"), "{1,\"x\";TRUE,2.5}");
    assert_eq!(f(&b, s, "=VALUETOTEXT(B1)"), "x"); assert_eq!(f(&b, s, "=VALUETOTEXT(B1,1)"), "\"x\""); assert_eq!(f(&b, s, "=VALUETOTEXT(B2,1)"), "2.5");
    assert_eq!(f(&b, s, "=PERCENTOF(A1,A1:B2)"), "0.285714285714286"); assert_eq!(f(&b, s, "=PERCENTOF(A1,B1)"), "#DIV/0!");
    assert_eq!(f(&b, s, "=LENB(\"abc\")&LEFTB(\"abc\",2)&RIGHTB(\"abc\",1)&MIDB(\"abcd\",2,2)&FINDB(\"c\",\"abc\")&SEARCHB(\"C\",\"abc\")&REPLACEB(\"abc\",1,1,\"z\")"), "3abcbc33zbc"); assert_eq!(f(&b, s, "=ISO.CEILING(4.3)"), "5");
    // 1/cos(1+i), checked against Excel's own answers.
    assert_eq!(f(&b, s, "=LEFT(IMSEC(\"1+i\"),12)"), "0.4983370305"); assert_eq!(f(&b, s, "=LEFT(IMCOSH(\"1+i\"),12)"), "0.8337300251"); assert_eq!(f(&b, s, "=IMSINH(\"0\")"), "0");
    // Excel's documented examples.
    assert_eq!(f(&b, s, "=ROUND(ACCRINT(DATE(2008,3,1),DATE(2008,8,31),DATE(2008,5,1),0.1,1000,2,0),4)"), "16.6667");
    assert_eq!(f(&b, s, "=ROUND(PRICEMAT(DATE(2008,2,15),DATE(2008,4,13),DATE(2007,11,11),0.061,0.061,0),4)"), "99.9845");
    assert_eq!(f(&b, s, "=ROUND(YIELDMAT(DATE(2008,3,15),DATE(2008,11,3),DATE(2007,11,8),0.0625,100.0123,0),6)"), "0.060954");
}
