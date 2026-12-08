use std::iter::Sum;
use std::ops::{Add, AddAssign, Neg, Sub};

use crate::Amount;

impl Amount {
    pub fn abs(self) -> Amount {
        Amount(self.0.abs())
    }
}

impl Add for Amount {
    type Output = Amount;
    fn add(self, rhs: Amount) -> Amount {
        Amount(self.0 + rhs.0)
    }
}

impl Sub for Amount {
    type Output = Amount;
    fn sub(self, rhs: Amount) -> Amount {
        Amount(self.0 - rhs.0)
    }
}

impl Neg for Amount {
    type Output = Amount;
    fn neg(self) -> Amount {
        Amount(-self.0)
    }
}

impl AddAssign for Amount {
    fn add_assign(&mut self, rhs: Amount) {
        self.0 += rhs.0;
    }
}

impl Sum for Amount {
    fn sum<I: Iterator<Item = Amount>>(iter: I) -> Amount {
        iter.fold(Amount(0), |a, b| a + b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic() {
        assert_eq!(Amount(500) + Amount(250), Amount(750));
        assert_eq!(Amount(500) - Amount(750), Amount(-250));
        assert_eq!(-Amount(5), Amount(-5));
        assert_eq!(Amount(-5).abs(), Amount(5));
        let mut a = Amount(1);
        a += Amount(2);
        assert_eq!(a, Amount(3));
        assert_eq!([Amount(1), Amount(2)].into_iter().sum::<Amount>(), Amount(3));
    }
}
