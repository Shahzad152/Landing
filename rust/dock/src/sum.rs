//! Sums typed into Start's search: + - * / ^, brackets, square roots and percentages, worked out as a desk calculator does.

struct Sum {
    s: Vec<char>,
    at: usize,
    /// Whether there was anything to work out: a number alone is no sum.
    any: bool,
}
impl Sum {
    fn eat(&mut self, c: char) -> bool {
        let is = self.s.get(self.at) == Some(&c);
        self.at += is as usize;
        is
    }
    fn all(&mut self) -> Option<f64> {
        let (mut a, _) = self.product()?;
        loop {
            let sign = if self.eat('+') { 1.0 } else if self.eat('-') { -1.0 } else { return Some(a) };
            let (b, percent) = self.product()?;
            self.any = true;
            // (200 + 10% is 220)
            a += sign * if percent { a * b } else { b };
        }
    }
    /// The value, and whether it is only a percentage.
    fn product(&mut self) -> Option<(f64, bool)> {
        let (mut a, mut percent) = self.power()?;
        loop {
            let over = if self.eat('*') { false } else if self.eat('/') { true } else { return Some((a, percent)) };
            let b = self.power()?.0;
            (self.any, percent) = (true, false);
            a = if over { a / b } else { a * b };
        }
    }
    fn power(&mut self) -> Option<(f64, bool)> {
        if self.eat('-') {
            return self.power().map(|(v, p)| (-v, p));
        }
        let mut v = if self.eat('√') {
            self.any = true;
            self.one()?.sqrt()
        } else {
            self.one()?
        };
        if self.eat('^') {
            self.any = true;
            v = v.powf(self.power()?.0);
        }
        let percent = self.eat('%');
        self.any |= percent;
        Some((if percent { v / 100.0 } else { v }, percent))
    }
    fn one(&mut self) -> Option<f64> {
        if self.eat('(') {
            return self.all().filter(|_| self.eat(')'));
        }
        let from = self.at;
        while self.s.get(self.at).is_some_and(|c| c.is_ascii_digit() || *c == '.') {
            self.at += 1;
        }
        self.s[from..self.at].iter().collect::<String>().parse().ok()
    }
}
/// One way to write each sign; nothing when there is something else in it.
fn plain(typed: &str) -> Option<Vec<char>> {
    let s: String = typed.to_lowercase().replace("sqrt", "√").replace(" of ", "*").replace("**", "^");
    // (two numbers with only a space between them are not one number)
    let words: Vec<&str> = s.split_whitespace().collect();
    if words.windows(2).any(|w| w[0].ends_with(|c: char| c.is_ascii_digit()) && w[1].starts_with(|c: char| c.is_ascii_digit())) {
        return None;
    }
    let s: Vec<char> = words.concat().chars().map(|c| match c { '×' | 'x' => '*', '÷' | ':' => '/', '−' | '–' => '-', c => c }).collect();
    let mut out = Vec::new();
    for (i, c) in s.iter().enumerate() {
        let thousand = || i > 0 && s[i - 1].is_ascii_digit() && s[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count() == 3;
        match c {
            ',' if thousand() => {}
            '0'..='9' | '.' | '+' | '-' | '*' | '/' | '^' | '%' | '(' | ')' | '√' => out.push(*c),
            _ => return None,
        }
    }
    Some(out)
}
/// The answer to what is typed, if it is a whole sum.
pub fn answer(typed: &str) -> Option<f64> {
    let mut s = Sum { s: plain(typed)?, at: 0, any: false };
    let v = s.all()?;
    (s.any && s.at == s.s.len() && v.is_finite()).then_some(v)
}
/// Whether these are numbers and signs, also while the sum is not finished.
pub fn begun(typed: &str) -> bool {
    plain(typed).is_some_and(|s| s.iter().any(|c| c.is_ascii_digit() || matches!(c, '(' | '√')))
}
/// As it is read, with `mark` between the thousands.
pub fn text(v: f64, mark: &str) -> String {
    if v != 0.0 && !(1e-6..1e15).contains(&v.abs()) {
        let s = format!("{v:.9e}");
        let (a, e) = s.split_once('e').unwrap_or((&s, "0"));
        return format!("{}e{e}", a.trim_end_matches('0').trim_end_matches('.'));
    }
    // (twelve figures: 0.1 + 0.2 is 0.3)
    let whole = v.abs().max(1.0).log10() as usize + 1;
    let s = format!("{:.*}", 12usize.saturating_sub(whole), v.abs());
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    let (n, rest) = s.split_at(s.find('.').unwrap_or(s.len()));
    let n: Vec<&str> = (0..n.len()).filter(|i| i == &0 || (n.len() - i) % 3 == 0).map(|i| &n[i..(i + 1..n.len()).find(|j| (n.len() - j) % 3 == 0).unwrap_or(n.len())]).collect();
    format!("{}{}{rest}", if v < 0.0 && s != "0" { "-" } else { "" }, n.join(mark))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sums() {
        for (typed, said) in [
            ("1250*18%", "225"), ("200+10%", "220"), ("200 - 10%", "180"), ("15% of 240", "36"), ("0.1+0.2", "0.3"), ("2+3*4", "14"), ("(2+3)*4", "20"), ("10/4", "2.5"),
            ("2^10", "1,024"), ("2^3^2", "512"), ("-2^2", "-4"), ("sqrt(16)+1", "5"), ("√9", "3"), ("1,234 × 2", "2,468"), ("7 ÷ 2", "3.5"), ("3x4", "12"), ("1000000*1.5", "1,500,000"),
            ("10-3-2", "5"), ("100/10/2", "5"), ("5*-3", "-15"), ("10/3", "3.33333333333"), ("50%", "0.5"), ("10^20", "1e20"), ("5-5", "0"), ("999999*1000", "999,999,000"), ("1/3", "0.33333333333"),
        ] {
            assert_eq!(answer(typed).map(|v| text(v, ",")).as_deref(), Some(said), "{typed}");
        }
        for typed in ["", "12", "1250*", "(2+3", "2+3)", "5/0", "notepad", "7-zip", "c++", "1 2+3", "1,2+3", "..", "x", "-", "1.2.3+1", "()", "2(3)"] {
            assert_eq!(answer(typed), None, "{typed}");
        }
        assert!(begun("(48+12)/") && begun("12") && begun("sqrt(") && !begun("x") && !begun("7-zip") && !begun("-") && !begun(""));
        assert_eq!(text(1234.5, ""), "1234.5");
    }
}
