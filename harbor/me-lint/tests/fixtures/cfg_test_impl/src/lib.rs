pub struct Number(pub u128);

#[cfg(test)]
impl From<f64> for Number {
    fn from(val: f64) -> Self {
        Number(val as u128)
    }
}
