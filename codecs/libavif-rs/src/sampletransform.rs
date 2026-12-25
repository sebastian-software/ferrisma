// Copyright 2024 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/sampletransform.c.
// The C entry points are in `c_api.rs`.

//! Sample transform expressions: arithmetic in postfix notation that computes
//! each sample of an image from the samples at the same position of other images.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use crate::plane::{InputPlane, InputRow, OutputPlane, Planes};
use crate::types::*;
use crate::utils::vec_with_capacity;

const RECIPES: [avifSampleTransformRecipe; 3] = [
    AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B,
    AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B,
    AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B,
];

pub(crate) const fn constant(constant: i32) -> avifSampleTransformToken {
    avifSampleTransformToken {
        type_0: AVIF_SAMPLE_TRANSFORM_CONSTANT,
        constant,
        inputImageItemIndex: 0,
    }
}

/// The sample of an input image. The first image has the index one.
pub(crate) const fn input(index: u8) -> avifSampleTransformToken {
    avifSampleTransformToken {
        type_0: AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX,
        constant: 0,
        inputImageItemIndex: index,
    }
}

pub(crate) const fn operator(operator: avifSampleTransformTokenType) -> avifSampleTransformToken {
    avifSampleTransformToken {
        type_0: operator,
        constant: 0,
        inputImageItemIndex: 0,
    }
}

/// The expression of a recipe, or `None` for a recipe without one.
pub(crate) fn recipe_tokens(
    recipe: avifSampleTransformRecipe,
) -> Option<&'static [avifSampleTransformToken]> {
    const PRODUCT: avifSampleTransformToken = operator(AVIF_SAMPLE_TRANSFORM_PRODUCT);
    const QUOTIENT: avifSampleTransformToken = operator(AVIF_SAMPLE_TRANSFORM_QUOTIENT);
    const SUM: avifSampleTransformToken = operator(AVIF_SAMPLE_TRANSFORM_SUM);
    const DIFFERENCE: avifSampleTransformToken = operator(AVIF_SAMPLE_TRANSFORM_DIFFERENCE);
    const OR: avifSampleTransformToken = operator(AVIF_SAMPLE_TRANSFORM_OR);

    match recipe {
        // (input 1 << 8) | input 2
        AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B => {
            Some(const { &[constant(256), input(1), PRODUCT, input(2), OR] })
        }
        // (input 1 << 4) + (input 2 >> 4)
        AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B => Some(
            const {
                &[
                    constant(16),
                    input(1),
                    PRODUCT,
                    input(2),
                    constant(16),
                    QUOTIENT,
                    SUM,
                ]
            },
        ),
        // (input 1 << 4) + input 2 - 128
        AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B => Some(
            const {
                &[
                    constant(16),
                    input(1),
                    PRODUCT,
                    input(2),
                    SUM,
                    constant(128),
                    DIFFERENCE,
                ]
            },
        ),
        _ => None,
    }
}

/// The recipe that has an equivalent expression, or `AVIF_SAMPLE_TRANSFORM_NONE`.
pub(crate) fn find_recipe(tokens: &[avifSampleTransformToken]) -> avifSampleTransformRecipe {
    RECIPES
        .into_iter()
        .find(|&recipe| {
            recipe_tokens(recipe).is_some_and(|candidate| is_equivalent(tokens, candidate))
        })
        .unwrap_or(AVIF_SAMPLE_TRANSFORM_NONE)
}

/// Whether two expressions have the same tokens. As in C, the indices of the input
/// images are not compared.
pub(crate) fn is_equivalent(
    a: &[avifSampleTransformToken],
    b: &[avifSampleTransformToken],
) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.type_0 == b.type_0
                && (a.type_0 != AVIF_SAMPLE_TRANSFORM_CONSTANT || a.constant == b.constant)
        })
}

/// Whether the expression has one result and uses only the given number of input
/// images.
pub(crate) fn is_valid(tokens: &[avifSampleTransformToken], input_count: usize) -> bool {
    let stack_size = tokens.iter().try_fold(0_usize, |stack_size, token| {
        match Token::new(token, input_count)? {
            Token::Constant(_) | Token::Input(_) => Some(stack_size + 1),
            Token::Unary(_) => (stack_size >= 1).then_some(stack_size),
            Token::Binary(_) => (stack_size >= 2).then(|| stack_size - 1),
        }
    });
    stack_size == Some(1)
}

/// Computes each sample of `output` from the samples of `inputs`. All images have
/// the same selection of planes.
pub(crate) fn apply(
    output: &Planes<OutputPlane>,
    bit_depth: avifSampleTransformBitDepth,
    tokens: &[avifSampleTransformToken],
    inputs: &[Planes<InputPlane>],
) -> Result<(), avifResult> {
    if !is_valid(tokens, inputs.len()) {
        return Err(AVIF_RESULT_INTERNAL_ERROR);
    }
    let same_dimensions = inputs
        .iter()
        .flat_map(|input| input.iter().zip(output))
        .all(|(input, output)| {
            let input = input.map(|plane| plane.layout().dimensions());
            input == output.map(|plane| plane.layout.dimensions())
        });
    if !same_dimensions {
        return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
    }
    if bit_depth != AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32 {
        return Err(AVIF_RESULT_NOT_IMPLEMENTED);
    }

    let mut expression = vec_with_capacity(tokens.len())?;
    expression.extend(
        tokens
            .iter()
            .filter_map(|token| Token::new(token, inputs.len())),
    );
    let mut stack = vec_with_capacity(expression.len() / 2 + 1)?;
    let mut input_rows: Vec<Option<InputRow>> = vec_with_capacity(inputs.len())?;

    for (channel, plane) in output.iter().enumerate() {
        let Some(plane) = plane else { continue };
        let (width, height) = plane.layout.dimensions();
        if width == 0 {
            continue;
        }
        let max_value = (1 << plane.layout.depth) - 1;
        for y in 0..height {
            let output_row = plane.row(y).ok_or(AVIF_RESULT_INTERNAL_ERROR)?;
            input_rows.clear();
            input_rows.extend(inputs.iter().map(|input| input[channel]?.row(y)));
            for x in 0..width {
                let sample = |index: usize| Some(input_rows[index]?.get(x).into());
                let value =
                    evaluate(&expression, &mut stack, sample).ok_or(AVIF_RESULT_INTERNAL_ERROR)?;
                output_row.set(x, value.clamp(0, max_value) as u16);
            }
        }
    }
    Ok(())
}

/// A token of a valid expression.
#[derive(Clone, Copy)]
enum Token {
    Constant(i32),
    /// The position of an image in the list of inputs.
    Input(usize),
    Unary(UnaryOperator),
    Binary(BinaryOperator),
}

#[derive(Clone, Copy)]
enum UnaryOperator {
    Negation,
    Absolute,
    Not,
    /// The position of the highest bit that is set.
    Bsr,
}

#[derive(Clone, Copy)]
enum BinaryOperator {
    Sum,
    Difference,
    Product,
    Quotient,
    And,
    Or,
    Xor,
    Pow,
    Min,
    Max,
}

impl Token {
    /// Returns `None` for an unknown token and for an input image that does not
    /// exist.
    fn new(token: &avifSampleTransformToken, input_count: usize) -> Option<Self> {
        use BinaryOperator::*;
        use UnaryOperator::*;
        Some(match token.type_0 {
            AVIF_SAMPLE_TRANSFORM_CONSTANT => Self::Constant(token.constant),
            AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX => {
                let index = usize::from(token.inputImageItemIndex).checked_sub(1)?;
                if index >= input_count {
                    return None;
                }
                Self::Input(index)
            }
            AVIF_SAMPLE_TRANSFORM_NEGATION => Self::Unary(Negation),
            AVIF_SAMPLE_TRANSFORM_ABSOLUTE => Self::Unary(Absolute),
            AVIF_SAMPLE_TRANSFORM_NOT => Self::Unary(Not),
            AVIF_SAMPLE_TRANSFORM_BSR => Self::Unary(Bsr),
            AVIF_SAMPLE_TRANSFORM_SUM => Self::Binary(Sum),
            AVIF_SAMPLE_TRANSFORM_DIFFERENCE => Self::Binary(Difference),
            AVIF_SAMPLE_TRANSFORM_PRODUCT => Self::Binary(Product),
            AVIF_SAMPLE_TRANSFORM_QUOTIENT => Self::Binary(Quotient),
            AVIF_SAMPLE_TRANSFORM_AND => Self::Binary(And),
            AVIF_SAMPLE_TRANSFORM_OR => Self::Binary(Or),
            AVIF_SAMPLE_TRANSFORM_XOR => Self::Binary(Xor),
            AVIF_SAMPLE_TRANSFORM_POW => Self::Binary(Pow),
            AVIF_SAMPLE_TRANSFORM_MIN => Self::Binary(Min),
            AVIF_SAMPLE_TRANSFORM_MAX => Self::Binary(Max),
            _ => return None,
        })
    }
}

impl UnaryOperator {
    fn apply(self, operand: i32) -> i32 {
        match self {
            Self::Negation => operand.saturating_neg(),
            Self::Absolute => operand.saturating_abs(),
            Self::Not => !operand,
            Self::Bsr if operand <= 0 => 0,
            Self::Bsr => operand.ilog2() as i32,
        }
    }
}

impl BinaryOperator {
    fn apply(self, left: i32, right: i32) -> i32 {
        match self {
            Self::Sum => left.saturating_add(right),
            Self::Difference => left.saturating_sub(right),
            Self::Product => left.saturating_mul(right),
            Self::Quotient if right == 0 => left,
            Self::Quotient => left.saturating_div(right),
            Self::And => left & right,
            Self::Or => left | right,
            Self::Xor => left ^ right,
            Self::Pow => match (left, right) {
                // Zero to the power of zero is zero here.
                (0 | 1, _) => left,
                (-1, _) => {
                    if right % 2 == 0 {
                        1
                    } else {
                        -1
                    }
                }
                (_, ..0) => 0,
                (_, 0..) => left.saturating_pow(right as u32),
            },
            Self::Min => left.min(right),
            Self::Max => left.max(right),
        }
    }
}

/// The value of the expression, or `None` if a sample is missing. The stack is an
/// argument only to reuse its allocation.
fn evaluate(
    expression: &[Token],
    stack: &mut Vec<i32>,
    sample: impl Fn(usize) -> Option<i32>,
) -> Option<i32> {
    stack.clear();
    for token in expression {
        let value = match *token {
            Token::Constant(constant) => constant,
            Token::Input(index) => sample(index)?,
            Token::Unary(operator) => operator.apply(stack.pop()?),
            Token::Binary(operator) => {
                let right = stack.pop()?;
                operator.apply(stack.pop()?, right)
            }
        };
        stack.push(value);
    }
    stack.pop()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plane::{PlaneByte, PlaneLayout};
    use core::cell::Cell;
    use core::mem::MaybeUninit;

    fn cells<const N: usize>(bytes: [u8; N]) -> [PlaneByte; N] {
        bytes.map(|byte| Cell::new(MaybeUninit::new(byte)))
    }

    fn output(width: usize, bytes: Option<&[PlaneByte]>) -> Planes<OutputPlane<'_>> {
        let layout = PlaneLayout {
            width,
            height: 1,
            row_bytes: width,
            depth: 8,
        };
        [Some(OutputPlane::new(layout, bytes)), None, None, None]
    }

    fn input_image(width: usize, bytes: Option<&[PlaneByte]>) -> Planes<InputPlane<'_>> {
        output(width, bytes).map(|plane| plane.map(InputPlane::of_values))
    }

    fn value(byte: &PlaneByte) -> u16 {
        let row = input_image(1, Some(core::slice::from_ref(byte)))[0];
        row.unwrap().row(0).unwrap().get(0)
    }

    fn apply_32b(
        output: &Planes<OutputPlane>,
        tokens: &[avifSampleTransformToken],
        inputs: &[Planes<InputPlane>],
    ) -> Result<(), avifResult> {
        apply(output, AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32, tokens, inputs)
    }

    #[test]
    fn recipes_are_found_and_need_two_inputs() {
        for recipe in RECIPES {
            let tokens = recipe_tokens(recipe).unwrap();
            assert_eq!(find_recipe(tokens), recipe);
            assert!(!is_valid(tokens, 1));
            assert!(is_valid(tokens, 2));
        }
        assert!(recipe_tokens(AVIF_SAMPLE_TRANSFORM_NONE).is_none());
        assert_eq!(find_recipe(&[]), AVIF_SAMPLE_TRANSFORM_NONE);
    }

    #[test]
    fn expressions_without_exactly_one_result_are_not_valid() {
        let sum = operator(AVIF_SAMPLE_TRANSFORM_SUM);
        assert!(!is_valid(&[], 0));
        assert!(!is_valid(&[constant(1), constant(2)], 0));
        assert!(!is_valid(&[constant(1), sum], 0));
        assert!(!is_valid(&[operator(AVIF_SAMPLE_TRANSFORM_NOT)], 0));
        assert!(!is_valid(&[operator(AVIF_SAMPLE_TRANSFORM_RESERVED)], 0));
        assert!(!is_valid(&[input(0)], 1));
        assert!(is_valid(&[constant(1), constant(2), sum], 0));
    }

    #[test]
    fn operators_saturate() {
        use BinaryOperator::*;
        const MIN: i32 = i32::MIN;
        const MAX: i32 = i32::MAX;
        assert_eq!(UnaryOperator::Negation.apply(MIN), MAX);
        assert_eq!(UnaryOperator::Absolute.apply(MIN), MAX);
        assert_eq!(UnaryOperator::Bsr.apply(MIN), 0);
        assert_eq!(UnaryOperator::Bsr.apply(MAX), 30);
        for (operator, left, right, expected) in [
            (Product, MIN, 2, MIN),
            (Quotient, MIN, -1, MAX),
            (Quotient, -7, 2, -3),
            (Quotient, 5, 0, 5),
            (Pow, 0, 0, 0),
            (Pow, -1, MIN, 1),
            (Pow, -1, -3, -1),
            (Pow, 2, -1, 0),
            (Pow, 7, 0, 1),
            (Pow, -2, 31, MIN),
            (Pow, -2, 32, MAX),
            (Pow, -2, 33, MIN),
            (Pow, 2, 31, MAX),
        ] {
            assert_eq!(operator.apply(left, right), expected);
        }
    }

    #[test]
    fn output_can_be_an_input_and_is_clamped() {
        let bytes = cells([0, 100, 200]);
        let tokens = [
            input(1),
            constant(2),
            operator(AVIF_SAMPLE_TRANSFORM_PRODUCT),
            constant(1),
            operator(AVIF_SAMPLE_TRANSFORM_DIFFERENCE),
        ];
        let result = apply_32b(
            &output(3, Some(&bytes)),
            &tokens,
            &[input_image(3, Some(&bytes))],
        );
        assert_eq!(result, Ok(()));
        assert_eq!(bytes.each_ref().map(value), [0, 199, 255]);
    }

    #[test]
    fn errors_have_the_order_of_the_c_code() {
        let bytes = cells([9, 9]);
        let output = output(1, Some(&bytes));
        let depth_16 = AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_16;

        let wider = [input_image(2, Some(&bytes))];
        let result = apply(&output, depth_16, &[], &wider);
        assert_eq!(result, Err(AVIF_RESULT_INTERNAL_ERROR));
        let result = apply(&output, depth_16, &[constant(1)], &wider);
        assert_eq!(result, Err(AVIF_RESULT_BMFF_PARSE_FAILED));
        let result = apply(&output, depth_16, &[constant(1)], &[]);
        assert_eq!(result, Err(AVIF_RESULT_NOT_IMPLEMENTED));

        // A plane without a buffer is an error only if the expression reads it.
        let missing = [input_image(1, None)];
        assert_eq!(apply_32b(&output, &[constant(1)], &missing), Ok(()));
        let result = apply_32b(&output, &[input(1)], &missing);
        assert_eq!(result, Err(AVIF_RESULT_INTERNAL_ERROR));
        assert_eq!(value(&bytes[0]), 1);
    }
}
