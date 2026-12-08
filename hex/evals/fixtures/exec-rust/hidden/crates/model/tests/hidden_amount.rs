use ledger_model::Amount;

#[test]
fn hidden_amount_arithmetic() {
    assert_eq!(Amount(500) + Amount(250), Amount(750));
    assert_eq!(Amount(500) - Amount(750), Amount(-250));
    assert_eq!(-Amount(5), Amount(-5));
    assert_eq!(Amount(-5).abs(), Amount(5));
    assert_eq!(Amount(5).abs(), Amount(5));
    let mut a = Amount(100);
    a += Amount(-30);
    assert_eq!(a, Amount(70));
}

#[test]
fn hidden_amount_sum() {
    let v = vec![Amount(100), Amount(-250), Amount(5)];
    assert_eq!(v.iter().copied().sum::<Amount>(), Amount(-145));
    assert_eq!(Vec::<Amount>::new().into_iter().sum::<Amount>(), Amount(0));
}
