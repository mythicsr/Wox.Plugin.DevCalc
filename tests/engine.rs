use wox_plugin_dev_calc::sheet::{Outcome, Sheet};

fn sheet(lines: &[&str]) -> Sheet {
    Sheet::new(lines.iter().map(|l| l.to_string()).collect(), Vec::new())
}

fn show(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Empty => String::new(),
        Outcome::Value { value, .. } => value.display(),
        Outcome::Function(signature) => format!("fn {signature}"),
        Outcome::Error(error) => error.key.to_string(),
    }
}

fn last(lines: &[&str]) -> String {
    show(sheet(lines).run().last().unwrap())
}

fn check(cases: &[(&str, &str)]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(input, expected)| {
            let actual = last(&[input]);
            (actual != *expected).then(|| format!("{input}: expected {expected}, got {actual}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn screenshot_example() {
    let outcomes = sheet(&["a = 1 + 2 x 3 # 赋值给a", "a = hex(a)", "b = 0x2fd", "\"hello\".base64", "max(sin(90º), 0b111, -PI)", "e"]).run();
    let shown: Vec<String> = outcomes.iter().map(show).collect();
    assert_eq!(shown, ["7", "0x7", "765", "aGVsbG8=", "7", "2.71828182845905"]);
}

#[test]
fn arithmetic_is_exact() {
    check(&[
        ("0.1 + 0.2", "0.3"),
        ("1/3*3", "1"),
        ("1/3", "0.333333333333333"),
        ("2/3", "0.666666666666667"),
        ("7/2", "3.5"),
        ("2**64", "18446744073709551616"),
        ("2**-2", "0.25"),
        ("-2**2", "-4"),
        ("2**3**2", "512"),
        ("(1+2)*3-4/2", "7"),
        ("12345678901234567890.5 + 1", "12345678901234567891.5"),
        ("1e3 + 1_000", "2000"),
        ("1.5e-3", "0.0015"),
        ("-0.05", "-0.05"),
        ("7 // 2", "3"),
        ("-7 % 3", "-1"),
        ("7.5 % 2", "1.5"),
        ("5!", "120"),
        ("20!", "2432902008176640000"),
        ("1e30 / 7", "1.42857142857143e29"),
        ("1/0", "err_zero"),
        ("0**-1", "err_zero"),
        ("10**5000", "err_too_large"),
        ("2**99999999999", "err_too_large"),
        ("1**99999999999", "1"),
        ("(-1)**99999999999", "-1"),
        ("(1+0.05/365)**3650", "1.64866481376547"),
        ("1701!", "err_too_large"),
        ("1.0000001**100000", "1.01005016657914"),
    ]);
}

#[test]
fn percent_and_implicit_multiplication() {
    check(&[
        ("200 + 10%", "220"),
        ("200 - 10%", "180"),
        ("200 * 10%", "20"),
        ("10%", "0.1"),
        ("10 % 3", "1"),
        ("10% + 1", "1.1"),
        ("2(3+4)", "14"),
        ("(1+2)(3+4)", "21"),
        ("2PI", "6.28318530717959"),
        ("2x3", "6"),
        ("2 x 3 x 4", "24"),
        ("2 × 3 ÷ 4", "1.5"),
        ("（1＋2）＊3", "9"),
        ("max（1，2）", "2"),
    ]);
    assert_eq!(last(&["x = 5", "x + 1"]), "6");
    assert_eq!(last(&["x = 5", "2x"]), "10");
    assert_eq!(last(&["x = 5", "x x x"]), "25");
    assert_eq!(last(&["a = 5", "a x 3"]), "15");
}

#[test]
fn bits_and_widths() {
    check(&[
        ("0xff & 0x0f", "15"),
        ("1 | 6 ^ 2", "5"),
        ("~5", "-6"),
        ("1 << 40", "1099511627776"),
        ("-8 >> 1", "-4"),
        ("-1 >>> 60", "15"),
        ("0xf0 & 0x80 == 0x80", "true"),
        ("u8(250) + 10", "4"),
        ("i8(200)", "-56"),
        ("u8(-1)", "255"),
        ("~u8(5)", "250"),
        ("hex(i8(-1))", "0xFF"),
        ("bin(u8(5))", "0b00000101"),
        ("hex(-5)", "-0x5"),
        ("hex(i32(-5))", "0xFFFFFFFB"),
        ("i32(2147483647) + 1", "-2147483648"),
        ("i32(-1) >>> 28", "15"),
        ("u8(1) << 9", "0"),
        ("u8(1) << 99999999999", "0"),
        ("1 << 99999999", "err_too_large"),
        ("0 << 99999999999", "0"),
        ("u8(3.9)", "3"),
        ("u8(7) / 2", "3.5"),
        ("popcount(0xff)", "8"),
        ("popcount(-1)", "64"),
        ("clz(u32(1))", "31"),
        ("ctz(8)", "3"),
        ("ctz(u16(0))", "16"),
        ("bit(5, 2)", "1"),
        ("hex(rotl(u8(0x81), 1))", "0x03"),
        ("hex(rotr(u8(0x81), 1))", "0xC0"),
        ("hex(rotl(u8(0x81), 0))", "0x81"),
        ("hex(bswap(u32(0x12345678)))", "0x78563412"),
        ("0xff.bin", "0b11111111"),
        ("5.hex", "0x5"),
        ("0o17", "15"),
        ("1.5 & 1", "err_needs_integer"),
        ("0b12", "err_number"),
    ]);
}

#[test]
fn functions_and_text() {
    check(&[
        ("sin(30°)", "0.5"),
        ("sin(180°)", "0"),
        ("cos(90°)", "0"),
        ("tan(45°)", "1"),
        ("tan(90°)", "err_undefined"),
        ("sqrt(16)", "4"),
        ("sqrt(2)", "1.4142135623731"),
        ("sqrt(0.25)", "0.5"),
        ("sqrt(-1)", "err_undefined"),
        ("sqrt(2)**2 == 2", "true"),
        ("log(1000)", "3"),
        ("log(8, 2)", "3"),
        ("log2(2**2000)", "2000"),
        ("ln(e)", "1"),
        ("ln(0)", "err_undefined"),
        ("round(2.675, 2)", "2.68"),
        ("round(-2.5)", "-3"),
        ("round(PI, 4)", "3.1416"),
        ("round(1234, -2)", "1200"),
        ("floor(-1.5)", "-2"),
        ("avg(1, 2, 4)", "2.33333333333333"),
        ("gcd(12, 18, 30)", "6"),
        ("lcm(4, 6)", "12"),
        ("min(3, 1, 2)", "1"),
        ("int(\"ff\", 16)", "255"),
        ("int(\"0b101\", 2)", "5"),
        ("\"aGVsbG8=\".unbase64", "hello"),
        ("“你好”.base64", "5L2g5aW9"),
        ("\"a b&c\".urlencode", "a%20b%26c"),
        ("\"a%20b\".urldecode", "a b"),
        ("\"hi\".tohex", "6869"),
        ("\"6869\".fromhex", "hi"),
        ("\"abc\".md5", "900150983cd24fb0d6963f7d28e17f72"),
        ("sha1(\"abc\")", "a9993e364706816aba3e25717850c26c9cd0d89d"),
        ("sha256(\"abc\")", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
        ("crc32(\"123456789\")", "cbf43926"),
        ("len(\"你好\")", "2"),
        ("\"a\" + 1", "a1"),
        ("\"abc\" * 2", "err_needs_number"),
        ("base64(5)", "err_needs_text"),
        ("\"x", "err_quote"),
        ("ord(\"A\").hex", "0x41"),
        ("chr(65)", "A"),
        ("1 < 2 && 3 != 4 ? 10 : 20", "10"),
        ("foo(1)", "err_function"),
        ("foo", "err_name"),
        ("sin", "err_needs_call"),
        ("sin()", "err_arguments"),
        ("1 +", "err_incomplete"),
        ("(1", "err_missing"),
        ("1 2", "err_unexpected"),
        ("5.", "5"),
    ]);
}

#[test]
fn variables_formulas_and_lines() {
    assert_eq!(last(&["单价 = 12.5", "数量 = 4", "单价 * 数量"]), "50");
    assert_eq!(last(&["f(x) = x**2 + 1", "f(3)"]), "10");
    assert_eq!(last(&["f(x) = x**2 + 1", "3.f"]), "10");
    assert_eq!(last(&["bmi(w, h) = w / h**2", "round(bmi(70, 1.75), 1)"]), "22.9");
    assert_eq!(last(&["f(n) = n <= 1 ? 1 : n * f(n - 1)", "f(20)"]), "2432902008176640000");
    assert_eq!(last(&["f(n) = f(n + 1)", "f(1)"]), "err_recursion");
    assert_eq!(last(&["f(n) = n < 2 ? n : f(n-1) + f(n-2)", "f(60)"]), "err_recursion");
    assert_eq!(last(&["f(x) = x", "f(1, 2)"]), "err_arguments");
    assert_eq!(last(&["10", "# note", "ans * 2"]), "20");
    assert_eq!(last(&["10", "$1 + 5"]), "15");
    assert_eq!(last(&["$2", "$3"]), "err_line_order");
    assert_eq!(last(&["1/0", "$1"]), "err_line_empty");
    assert_eq!(last(&["a = 1", "a += 4", "a"]), "5");
}

#[test]
fn references_follow_their_line() {
    let texts = |s: &Sheet| s.lines.iter().map(|l| l.text.clone()).collect::<Vec<_>>();
    let mut s = sheet(&["10", "20", "$1 + $2 # $2", "\"$2\""]);
    s.insert(1, "15");
    assert_eq!(texts(&s), ["10", "15", "20", "$1 + $3 # $2", "\"$2\""]);
    s.remove(1);
    assert_eq!(texts(&s), ["10", "20", "$1 + $2 # $2", "\"$2\""]);
    s.remove(0);
    assert_eq!(texts(&s), ["20", "$? + $1 # $2", "\"$2\""]);
    assert_eq!(show(&s.run()[1]), "err_deleted_line");
}

#[test]
fn editing_saving_and_clearing() {
    let mut s = sheet(&["1"]);
    assert_eq!(s.edit(0, "a = 2\r\nb = 3\na * b"), 2);
    assert_eq!(show(&s.run()[2]), "6");
    let copy = Sheet::load(&s.save());
    assert_eq!(copy.lines.len(), 3);
    s.clear();
    assert!(s.is_blank());
    s.clear();
    s.restore();
    assert_eq!(s.lines.len(), 3);
    assert_eq!(Sheet::load("broken").lines.len(), 1);
    assert_eq!(Sheet::load("{}").lines.len(), 1);
}

#[test]
fn hostile_input_is_rejected_quickly() {
    let started = std::time::Instant::now();
    for input in ["(".repeat(3_000), "-".repeat(3_000), "1".to_string() + &"+1".repeat(1_900), "!".repeat(3_000), "1".to_string() + &"!".repeat(3_000),
        "2**".repeat(1_000) + "2", "((((9**999)**9)**9)**9)".into(), "9".repeat(4_001), "1700!**9 * 1700!".into(), "a?".repeat(1_000)] {
        let shown = last(&[&input]);
        assert!(shown.starts_with("err_"), "{} -> {}", &input[..20.min(input.len())], &shown[..40.min(shown.len())]);
    }
    assert!(started.elapsed().as_millis() < 2_000, "{:?}", started.elapsed());
}

/// WebAssembly gives the plugin a 1 MiB stack. Run with `--release`; debug frames are far larger.
#[test]
#[cfg(not(debug_assertions))]
fn deepest_accepted_input_fits_half_the_plugin_stack() {
    let cases: [(&str, &[&str], &str); 4] = [
        ("recursion", &["f(n) = f(n + 1)", "f(1)"], "err_recursion"),
        ("wide recursion", &["f(n) = n > 0 ? (1 + (1 + (1 + f(n - 1)))) : 0", "f(9999)"], "err_recursion"),
        ("parentheses", &[&("(".repeat(60) + "1" + &")".repeat(60))], "1"),
        ("chain", &[&("1".to_string() + &"+1".repeat(399))], "400"),
    ];
    for (name, lines, expected) in cases {
        let lines: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
        let run = move || last(&lines.iter().map(String::as_str).collect::<Vec<_>>());
        let shown = std::thread::Builder::new().stack_size(512 << 10).spawn(run).unwrap().join().unwrap();
        assert_eq!(shown, expected, "{name}");
    }
}

#[test]
fn sizes_and_previews() {
    check(&[
        ("1000000B", "1000000 B"),
        ("1.5GB + 200MB", "1700000000 B"),
        ("10g / 4m", "2500"),
        ("1t / 1tib", "0.9094947017729282379150390625"),
        ("512 KiB", "524288 B"),
        ("2 x 3k", "6000 B"),
        ("4kb x 2", "8000 B"),
        ("1GB.mib", "953.67431640625"),
        ("1gib.gb", "1.073741824"),
        ("hex(1MiB)", "0x100000"),
        ("round(1GB / 3)", "333333333 B"),
        ("10MB % 3MB", "1000000 B"),
        ("1MB + 10%", "1100000 B"),
        ("sum(1k, 2k)", "3000 B"),
        ("max(1MiB, 1MB)", "1048576 B"),
        ("1MB > 1000k", "false"),
        ("1MiB > 1MB", "true"),
        ("1MB << 1", "2000000 B"),
        ("0B", "0 B"),
        ("0b11", "3"),
        ("0xb", "11"),
        ("2e", "5.43656365691809"),
        ("0.5kb", "500 B"),
    ]);
    assert_eq!(last(&["m = 3", "2m"]), "6");
    assert_eq!(last(&["b = 5", "10 / 2b"]), "1");
    assert_eq!(last(&["f(t) = 2t", "f(4)"]), "8");
    let small = |line: &str| match &sheet(&[line]).run()[0] {
        Outcome::Value { value, .. } => wox_plugin_dev_calc::value::preview(value).into_iter().map(|(_, text)| text).collect::<Vec<_>>().join(" · "),
        _ => "none".into(),
    };
    for (line, expected) in [
        ("1000000B", "1 MB · 976.56 KiB"),
        ("1.5GB + 200MB", "1.7 GB · 1.58 GiB"),
        ("1GiB", "1.07 GB · 1 GiB"),
        ("999999B", "1 MB · 976.56 KiB"),
        ("-2MB", "-2 MB · -1.91 MiB"),
        ("1000B", "1 KB"),
        ("12B", ""),
        ("765", "0x2FD"),
        ("1000000", "1,000,000 · 0xF4240"),
        ("hex(1000)", "1,000"),
        ("7", ""),
        ("1.5", ""),
    ] {
        assert_eq!(small(line), expected, "{line}");
    }
    let Outcome::Value { value, .. } = &sheet(&["1MB"]).run()[0] else { panic!() };
    assert_eq!(value.copy_text(), "1000000");
}

#[test]
fn unit_buttons() {
    for (before, after) in [
        ("1000", "1000MB"),
        ("10KB", "10MB"),
        ("10 kib", "10 MB"),
        ("1GB + 200", "1GB + 200MB"),
        ("1GB +", "1GB + 1MB"),
        ("", "1MB"),
        ("(1 + 2)", "(1 + 2) * 1MB"),
        ("0x1b", "0x1b * 1MB"),
        ("$1", "$1 * 1MB"),
        ("a = 5 # size", "a = 5MB # size"),
        ("“#”", "“#” * 1MB"),
    ] {
        assert_eq!(wox_plugin_dev_calc::sheet::with_unit(before, "MB"), after);
    }
}

#[test]
fn highlighting() {
    use wox_plugin_dev_calc::highlight::{defined_name, highlight};
    let names = ["m".to_string()].into();
    let show = |line: &str| {
        let parts = highlight(line, &names);
        assert_eq!(parts.iter().map(|(_, text)| text.as_str()).collect::<String>(), line, "keeps every character");
        parts.iter().filter(|(_, text)| text != " ").map(|(kind, text)| format!("{}:{text}", &format!("{kind:?}")[..2])).collect::<Vec<_>>().join(" ")
    };
    for (line, expected) in [
        ("a = 1.5GB + 0x1F # 注释", "Va:a Op:= Nu:1.5 Un:GB Op:+ Nu:0x1F Co:# 注释"),
        ("2m + 3k", "Nu:2 Va:m Op:+ Nu:3 Un:k"),
        ("f(t) = 2t x 3", "Fu:f Op:( Va:t Op:) Op:= Nu:2 Va:t Op:x Nu:3"),
        ("\"a b\".md5 + $2", "Te:\"a b\" Op:. Fu:md5 Op:+ Li:$2"),
        ("max(PI，“未完", "Fu:max Op:( Co:PI Op:， Te:“未完"),
        ("'a\\", "Te:'a\\"),
        ("$", "Li:$"),
        ("0x", "Nu:0x"),
        ("1e", "Nu:1 Co:e"),
        ("😀@", "Op:😀@"),
    ] {
        assert_eq!(show(line), expected);
    }
    for (line, name) in [("a = 1", Some("a")), ("f(x, y) = x", Some("f")), ("a == 1", None), ("1 = 2", None), ("a", None), ("", None), ("f(", None)] {
        assert_eq!(defined_name(line).as_deref(), name, "{line}");
    }
}
