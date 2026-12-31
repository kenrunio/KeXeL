use serde_json::json;
use sheets::{handle, App};
#[test] fn huge_numbers_do_not_crash() {
    std::env::set_var("KEXEL_SETTINGS", std::env::temp_dir().join("kexel_big_settings.json")); std::env::set_var("KEXEL_VERSIONS", std::env::temp_dir().join("kexel_big_versions"));
    let tries = ["1e308", "1e400", "=10^308*10", "=2^1024", "=FACT(170)", "=FACT(171)", "=1e308*1e308", "99999999999999999999999999999", "=SEQUENCE(1e7)", "=SEQUENCE(100000,100000)", "=RANDARRAY(1e6,1e6)", "=REPT(\"x\",1e9)", "=10^300", "=-1e308*10", "=DATE(99999,1,1)", "=TEXT(1e300,\"#,##0\")", "=TEXT(1e300,\"0.00E+00\")", "=1e300", "=ROMAN(1e300)", "=BASE(1e300,2)", "=DEC2BIN(1e300)", "=CHAR(1e300)", "=MID(\"a\",1e300,1)", "=LEFT(\"a\",1e300)", "=WEEKDAY(1e300)", "=EDATE(1e300,1)", "=TEXT(1e15,\"dd/mm/yyyy\")", "=1e15", "=COMBIN(1e300,2)", "=MROUND(1e300,3)", "=FIXED(1e300,2)", "=DOLLAR(1e300)", "=ROUND(1e300,-400)", "=ROUND(1e300,400)", "=SEQUENCE(3,1,1e308,1e308)", "=BIN2DEC(1e300)", "=HEX2DEC(\"FFFFFFFFFFFFFFFF\")"];
    for t in tries { let a = App::new(None); let s = handle(&a, "state", &json!({})).unwrap()["state"]["sheet"]["id"].as_u64().unwrap();
        eprintln!("trying {t}"); let _ = handle(&a, "enter", &json!({ "s": s, "cells": [[0, 0, t]] })); let _ = handle(&a, "view", &json!({ "s": s, "areas": [[0, 0, 40, 20]] }));
        for f in ["#,##0", "0.00%", "dd/mm/yyyy", "hh:mm", "0.00E+00", "\"₪\"#,##0.00", "# ?/?"] { let _ = handle(&a, "format", &json!({ "s": s, "areas": [[0, 0, 0, 0]], "p": { "fmt": f } })); let _ = handle(&a, "view", &json!({ "s": s, "areas": [[0, 0, 2, 2]] })); }
        let _ = handle(&a, "fill", &json!({ "s": s, "q": [0, 0, 0, 0], "to": [0, 0, 30, 0] })); let _ = handle(&a, "view", &json!({ "s": s, "areas": [[0, 0, 40, 2]] })); }
}
