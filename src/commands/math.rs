use crate::logging::reply;
use crate::{Context, Error};

#[derive(Debug, Clone, Copy, PartialEq, Eq, poise::ChoiceParameter)]
pub enum Operator {
    #[name = "+"]
    Add,
    #[name = "-"]
    Sub,
    #[name = "×"]
    Mul,
    #[name = "÷"]
    Div,
}

/// Calculate `a <op> b`. Returns an error on division by zero or if the result doesn't
/// fit in an `i32`.
pub fn compute(a: i32, op: Operator, b: i32) -> Result<i32, &'static str> {
    let result = match op {
        Operator::Add => a.checked_add(b),
        Operator::Sub => a.checked_sub(b),
        Operator::Mul => a.checked_mul(b),
        Operator::Div if b == 0 => return Err("Division by zero."),
        Operator::Div => a.checked_div(b),
    };
    result.ok_or("The result is too large.")
}

/// Do some simple integer math.
#[poise::command(slash_command, category = "General")]
pub async fn math(
    ctx: Context<'_>,
    #[description = "First number"] a: i32,
    #[description = "Operator"] op: Operator,
    #[description = "Second number"] b: i32,
) -> Result<(), Error> {
    let result = compute(a, op, b)?;
    reply(ctx, result.to_string()).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_operations() {
        assert_eq!(compute(2, Operator::Add, 3), Ok(5));
        assert_eq!(compute(2, Operator::Sub, 3), Ok(-1));
        assert_eq!(compute(4, Operator::Mul, -3), Ok(-12));
        assert_eq!(compute(7, Operator::Div, 2), Ok(3));
    }

    #[test]
    fn division_by_zero() {
        assert_eq!(compute(1, Operator::Div, 0), Err("Division by zero."));
    }

    #[test]
    fn overflow_is_an_error() {
        let too_large = Err("The result is too large.");
        assert_eq!(compute(i32::MAX, Operator::Add, 1), too_large);
        assert_eq!(compute(i32::MIN, Operator::Sub, 1), too_large);
        assert_eq!(compute(i32::MAX, Operator::Mul, 2), too_large);
        assert_eq!(compute(i32::MIN, Operator::Div, -1), too_large);
    }
}
