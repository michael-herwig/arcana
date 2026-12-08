//! `difflib.get_close_matches(word, possibilities, n=1, cutoff=0.6)` as the
//! unknown-key suggestion uses it: Python's `SequenceMatcher` ratio with
//! `autojunk` on and no junk predicate.

use std::collections::HashMap;

/// The longest run `a[i..i+k] == b[j..j+k]` inside the given windows, the
/// earliest one on a tie: `find_longest_match` of `SequenceMatcher`.
struct Matcher<'a> {
    a: &'a [char],
    b: &'a [char],
    b2j: HashMap<char, Vec<usize>>,
}

impl<'a> Matcher<'a> {
    fn new(a: &'a [char], b: &'a [char]) -> Self {
        let mut b2j: HashMap<char, Vec<usize>> = HashMap::new();
        for (j, c) in b.iter().enumerate() {
            b2j.entry(*c).or_default().push(j);
        }
        if b.len() >= 200 {
            // autojunk: an element that makes up more than 1% of `b` is dropped from the index.
            let ntest = b.len().div_euclid(100) + 1;
            b2j.retain(|_, idxs| idxs.len() <= ntest);
        }
        Self { a, b, b2j }
    }

    fn same(&self, i: usize, j: usize) -> bool {
        matches!((self.a.get(i), self.b.get(j)), (Some(x), Some(y)) if x == y)
    }

    fn longest(&self, alo: usize, ahi: usize, blo: usize, bhi: usize) -> (usize, usize, usize) {
        let (mut best_a, mut best_b, mut best_len) = (alo, blo, 0usize);
        let mut j2len: HashMap<usize, usize> = HashMap::new();
        for i in alo..ahi {
            let mut newj2len: HashMap<usize, usize> = HashMap::new();
            let positions = self.a.get(i).and_then(|c| self.b2j.get(c));
            for &j in positions.into_iter().flatten() {
                if j < blo {
                    continue;
                }
                if j >= bhi {
                    break;
                }
                let k = j
                    .checked_sub(1)
                    .and_then(|prev| j2len.get(&prev))
                    .copied()
                    .unwrap_or(0)
                    + 1;
                newj2len.insert(j, k);
                if k > best_len {
                    best_a = i + 1 - k;
                    best_b = j + 1 - k;
                    best_len = k;
                }
            }
            j2len = newj2len;
        }
        while best_a > alo && best_b > blo && self.same(best_a - 1, best_b - 1) {
            best_a -= 1;
            best_b -= 1;
            best_len += 1;
        }
        while best_a + best_len < ahi
            && best_b + best_len < bhi
            && self.same(best_a + best_len, best_b + best_len)
        {
            best_len += 1;
        }
        (best_a, best_b, best_len)
    }

    /// The sum of the sizes of the matching blocks.
    fn matches(&self) -> usize {
        let mut queue = vec![(0, self.a.len(), 0, self.b.len())];
        let mut total = 0;
        while let Some((alo, ahi, blo, bhi)) = queue.pop() {
            let (i, j, k) = self.longest(alo, ahi, blo, bhi);
            if k == 0 {
                continue;
            }
            total += k;
            if alo < i && blo < j {
                queue.push((alo, i, blo, j));
            }
            if i + k < ahi && j + k < bhi {
                queue.push((i + k, ahi, j + k, bhi));
            }
        }
        total
    }
}

fn as_f64(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// `SequenceMatcher(None, x, word).ratio()`.
fn ratio(x: &str, word: &str) -> f64 {
    let a: Vec<char> = x.chars().collect();
    let b: Vec<char> = word.chars().collect();
    let length = a.len() + b.len();
    if length == 0 {
        return 1.0;
    }
    2.0 * as_f64(Matcher::new(&a, &b).matches()) / as_f64(length)
}

/// The single best match of `word` among `possibilities` with a ratio of at
/// least `cutoff`: the highest ratio, the later string on a tie.
#[must_use]
pub(crate) fn close_match<'a>(
    word: &str,
    possibilities: &[&'a str],
    cutoff: f64,
) -> Option<&'a str> {
    possibilities
        .iter()
        .map(|x| (ratio(x, word), *x))
        .filter(|(score, _)| *score >= cutoff)
        .max_by(|(s1, x1), (s2, x2)| s1.total_cmp(s2).then_with(|| x1.cmp(x2)))
        .map(|(_, x)| x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratios_match_python_sequence_matcher() {
        // Python 3.14: SequenceMatcher(None, "max-workers", "max-worker").ratio()
        let got = ratio("max-workers", "max-worker");
        assert!((got - 2.0 * 10.0 / 21.0).abs() < 1e-12, "{got}");
        assert!((ratio("abcd", "bcde") - 0.75).abs() < 1e-12);
        assert!((ratio("", "") - 1.0).abs() < 1e-12);
        assert!(ratio("xyz", "abc").abs() < 1e-12);
    }

    #[test]
    fn picks_the_best_above_the_cutoff() {
        let valid = ["models", "adversary", "finder", "limits", "perspectives"];
        assert_eq!(close_match("model", &valid, 0.6), Some("models"));
        assert_eq!(close_match("limit", &valid, 0.6), Some("limits"));
        assert_eq!(close_match("zzz", &valid, 0.6), None);
        // equal ratios: the larger string wins, as `heapq.nlargest` orders (score, x).
        assert_eq!(close_match("ab", &["aa", "ac"], 0.4), Some("ac"));
    }

    #[test]
    fn popular_elements_of_a_long_word_are_junk() {
        // 250 `a` and one `b`: `a` is popular, so only the `b` anchors a match,
        // which then extends over the `a` before it.
        let long = format!("{}b", "a".repeat(250));
        assert!((ratio("ab", &long) - 4.0 / 253.0).abs() < 1e-12);
        assert!(ratio("aaaa", &long) < 0.6);
    }
}
