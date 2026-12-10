//! Bounded arithmetic for numeric input fields. No variables, code execution, or non-finite results.
pub fn evaluate(text: &str) -> Option<f64> {
    if text.len() > 4096 {
        return None;
    }
    let mut p = Parser {
        text: text.as_bytes(),
        at: 0,
        depth: 0,
    };
    let value = p.sum()?;
    p.space();
    (p.at == p.text.len() && value.is_finite()).then_some(value)
}
struct Parser<'a> {
    text: &'a [u8],
    at: usize,
    depth: usize,
}
impl Parser<'_> {
    fn space(&mut self) {
        while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.space();
        if self.text.get(self.at) == Some(&c) {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        loop {
            if self.eat(b'+') {
                v += self.product()?;
            } else if self.eat(b'-') {
                v -= self.product()?;
            } else {
                return v.is_finite().then_some(v);
            }
        }
    }
    fn product(&mut self) -> Option<f64> {
        let mut v = self.atom()?;
        loop {
            if self.eat(b'*') {
                v *= self.atom()?;
            } else if self.eat(b'/') {
                let d = self.atom()?;
                if d == 0.0 {
                    return None;
                }
                v /= d;
            } else {
                return v.is_finite().then_some(v);
            }
        }
    }
    fn atom(&mut self) -> Option<f64> {
        if self.depth >= 64 {
            return None;
        }
        self.depth += 1;
        let value = if self.eat(b'+') {
            self.atom()?
        } else if self.eat(b'-') {
            -self.atom()?
        } else if self.eat(b'(') {
            let v = self.sum()?;
            if !self.eat(b')') {
                return None;
            }
            v
        } else {
            self.space();
            let start = self.at;
            while self
                .text
                .get(self.at)
                .is_some_and(|c| c.is_ascii_digit() || *c == b'.')
            {
                self.at += 1;
            }
            if self
                .text
                .get(self.at)
                .is_some_and(|c| *c == b'e' || *c == b'E')
            {
                self.at += 1;
                if self
                    .text
                    .get(self.at)
                    .is_some_and(|c| *c == b'+' || *c == b'-')
                {
                    self.at += 1;
                }
                while self.text.get(self.at).is_some_and(u8::is_ascii_digit) {
                    self.at += 1;
                }
            }
            std::str::from_utf8(&self.text[start..self.at])
                .ok()?
                .parse::<f64>()
                .ok()?
        };
        self.depth -= 1;
        value.is_finite().then_some(value)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn precedence_parentheses_unary_and_decimals() {
        for (text, value) in [
            ("25+6", 31.0),
            ("(80-2*6)/3", 68.0 / 3.0),
            ("2*-3+7", 1.0),
            ("-(4+2)/3", -2.0),
            ("1e2/4", 25.0),
            (".5 * 4", 2.0),
        ] {
            assert_eq!(evaluate(text), Some(value), "{text}");
        }
    }
    #[test]
    fn invalid_or_unbounded_expressions_are_rejected() {
        for text in [
            "1/0",
            "0/0",
            "1e999",
            "NaN",
            "inf",
            "2+",
            "(2+3",
            "2) trailing",
            "2foo",
            "2**3",
            "1.2.3",
            "",
        ] {
            assert!(evaluate(text).is_none(), "{text}");
        }
        assert!(evaluate(&"(".repeat(100)).is_none());
        assert!(evaluate(&"1+".repeat(3000)).is_none());
    }
    #[test]
    fn subtraction_and_division_are_left_associative() {
        for (text, value) in [
            ("8-2-1", 5.0),
            ("10/4/5", 0.5),
            ("8/2/2", 2.0),
            ("8-2+1", 7.0),
            ("100-10-5-1", 84.0),
        ] {
            assert_eq!(evaluate(text), Some(value), "{text}");
        }
    }
    #[test]
    fn whitespace_around_and_inside_expressions_is_ignored() {
        for (text, value) in [
            (" 8 - 2 - 1 ", 5.0),
            ("( 1 + 2 ) * 3", 9.0),
            ("\t2*\r\n3", 6.0),
            ("(1+2)\r\n/3", 1.0),
        ] {
            assert_eq!(evaluate(text), Some(value), "{text:?}");
        }
        assert!(evaluate("1 2").is_none());
    }
    #[test]
    fn repeated_unary_signs_are_applied() {
        for (text, value) in [
            ("--3", 3.0),
            ("---3", -3.0),
            ("+-3", -3.0),
            ("-+3", -3.0),
            ("- - 3", 3.0),
            ("--(4-1)", 3.0),
        ] {
            assert_eq!(evaluate(text), Some(value), "{text}");
        }
    }
    #[test]
    fn finite_operands_that_overflow_to_infinity_are_rejected() {
        for text in [
            "1e200*1e200",
            "1e308*10",
            "10*1e308",
            "1e200*-1e200",
            "(1e200*1e200)/1e200",
        ] {
            assert!(evaluate(text).is_none(), "{text}");
        }
        assert_eq!(evaluate("1e200/1e200"), Some(1.0));
    }
    #[test]
    fn nesting_depth_boundary() {
        let nested = |depth: usize| format!("{}1{}", "(".repeat(depth), ")".repeat(depth));
        assert_eq!(evaluate(&nested(1)), Some(1.0));
        assert_eq!(evaluate(&nested(63)), Some(1.0));
        assert!(evaluate(&nested(64)).is_none());
        assert!(evaluate(&nested(100)).is_none());
    }
}
