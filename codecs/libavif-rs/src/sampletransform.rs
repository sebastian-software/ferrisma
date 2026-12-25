// Copyright 2024 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/sampletransform.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::avif::{
    avifImagePlane, avifImagePlaneHeight, avifImagePlaneRowBytes, avifImagePlaneWidth,
    avifImageUsesU16,
};
use crate::mem::{avifAlloc, avifFree};
use crate::types::*;
use crate::utils::{avifArrayCreate, avifArrayDestroy, avifArrayPush};

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifSampleTransformExpressionIsValid"
)]
pub unsafe extern "C" fn avifSampleTransformExpressionIsValid(
    tokens: *const avifSampleTransformExpression,
    numInputImageItems: u32,
) -> avifBool {
    let mut stackSize: u32 = 0;
    let mut t: u32 = 0;
    while t < (*tokens).count {
        let token: *const avifSampleTransformToken = (*tokens).tokens.offset(t as isize);
        if ((*token).type_0 >= AVIF_SAMPLE_TRANSFORM_RESERVED) {
            return AVIF_FALSE;
        }
        if (*token).type_0 == AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX {
            if ((*token).inputImageItemIndex as i32 == 0) {
                return AVIF_FALSE;
            }
            if ((*token).inputImageItemIndex as u32 > numInputImageItems) {
                return AVIF_FALSE;
            }
        }
        if (*token).type_0 < AVIF_SAMPLE_TRANSFORM_FIRST_UNARY_OPERATOR {
            stackSize = stackSize.wrapping_add(1);
        } else if (*token).type_0 < AVIF_SAMPLE_TRANSFORM_FIRST_BINARY_OPERATOR {
            if (stackSize < 1) {
                return AVIF_FALSE;
            }
        } else {
            if (stackSize < 2) {
                return AVIF_FALSE;
            }
            stackSize = stackSize.wrapping_sub(1);
        }
        t = t.wrapping_add(1);
    }
    if (stackSize != 1) {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifSampleTransformExpressionIsEquivalentTo"
)]
pub unsafe extern "C" fn avifSampleTransformExpressionIsEquivalentTo(
    a: *const avifSampleTransformExpression,
    b: *const avifSampleTransformExpression,
) -> avifBool {
    if (*a).count != (*b).count {
        return AVIF_FALSE;
    }
    let mut t: u32 = 0;
    while t < (*a).count {
        let aToken: *const avifSampleTransformToken = (*a).tokens.offset(t as isize);
        let bToken: *const avifSampleTransformToken = (*b).tokens.offset(t as isize);
        if (*aToken).type_0 != (*bToken).type_0
            || (*aToken).type_0 == AVIF_SAMPLE_TRANSFORM_CONSTANT
                && (*aToken).constant != (*bToken).constant
        {
            return AVIF_FALSE;
        }
        t = t.wrapping_add(1);
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifPushConstant(
    expression: *mut avifSampleTransformExpression,
    constant: i32,
) -> avifBool {
    let token: *mut avifSampleTransformToken =
        avifArrayPush(expression as *mut core::ffi::c_void) as *mut avifSampleTransformToken;
    if token.is_null() {
        return AVIF_FALSE;
    }
    (*token).type_0 = AVIF_SAMPLE_TRANSFORM_CONSTANT;
    (*token).constant = constant;
    AVIF_TRUE
}
unsafe extern "C" fn avifPushInputImageItem(
    expression: *mut avifSampleTransformExpression,
    inputImageItemIndex: u8,
) -> avifBool {
    let token: *mut avifSampleTransformToken =
        avifArrayPush(expression as *mut core::ffi::c_void) as *mut avifSampleTransformToken;
    if token.is_null() {
        return AVIF_FALSE;
    }
    (*token).type_0 = AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX;
    (*token).inputImageItemIndex = inputImageItemIndex;
    AVIF_TRUE
}
unsafe extern "C" fn avifPushOperator(
    expression: *mut avifSampleTransformExpression,
    operator: avifSampleTransformTokenType,
) -> avifBool {
    let token: *mut avifSampleTransformToken =
        avifArrayPush(expression as *mut core::ffi::c_void) as *mut avifSampleTransformToken;
    if token.is_null() {
        return AVIF_FALSE;
    }
    (*token).type_0 = operator as u8 as avifSampleTransformTokenType;
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifSampleTransformRecipeToExpression"
)]
pub unsafe extern "C" fn avifSampleTransformRecipeToExpression(
    recipe: avifSampleTransformRecipe,
    expression: *mut avifSampleTransformExpression,
) -> avifResult {
    if recipe == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B {
        if avifArrayCreate(
            expression as *mut core::ffi::c_void,
            size_of::<avifSampleTransformToken>() as u32,
            5,
        ) == 0
        {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        if avifPushConstant(expression, 256) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushInputImageItem(expression, 1) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_PRODUCT) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushInputImageItem(expression, 2) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_OR) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        return AVIF_RESULT_OK;
    }
    if recipe == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B {
        if avifArrayCreate(
            expression as *mut core::ffi::c_void,
            size_of::<avifSampleTransformToken>() as u32,
            7,
        ) == 0
        {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        if avifPushConstant(expression, 16) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushInputImageItem(expression, 1) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_PRODUCT) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushInputImageItem(expression, 2) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushConstant(expression, 16) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_QUOTIENT) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_SUM) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        return AVIF_RESULT_OK;
    }
    if recipe == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B {
        if avifArrayCreate(
            expression as *mut core::ffi::c_void,
            size_of::<avifSampleTransformToken>() as u32,
            7,
        ) == 0
        {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        if avifPushConstant(expression, 16) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushInputImageItem(expression, 1) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_PRODUCT) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushInputImageItem(expression, 2) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_SUM) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushConstant(expression, 128) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_DIFFERENCE) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        return AVIF_RESULT_OK;
    }
    AVIF_RESULT_INVALID_ARGUMENT
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifSampleTransformExpressionToRecipe"
)]
pub unsafe extern "C" fn avifSampleTransformExpressionToRecipe(
    expression: *const avifSampleTransformExpression,
    recipe: *mut avifSampleTransformRecipe,
) -> avifResult {
    *recipe = AVIF_SAMPLE_TRANSFORM_NONE;
    let kAllRecipes: [avifSampleTransformRecipe; 3] = [
        AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B,
        AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B,
        AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B,
    ];
    let mut i: usize = 0;
    while i
        < (size_of::<[avifSampleTransformRecipe; 3]>())
            .wrapping_div(size_of::<avifSampleTransformRecipe>())
    {
        let candidateRecipe: avifSampleTransformRecipe = kAllRecipes[i];
        let mut candidateExpression: avifSampleTransformExpression =
            avifSampleTransformExpression {
                tokens: core::ptr::null_mut(),
                elementSize: 0,
                count: 0,
                capacity: 0,
            };
        let result__: avifResult =
            avifSampleTransformRecipeToExpression(candidateRecipe, &mut candidateExpression);
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
        let equivalence: avifBool =
            avifSampleTransformExpressionIsEquivalentTo(expression, &candidateExpression);
        avifArrayDestroy(
            &mut candidateExpression as *mut avifSampleTransformExpression
                as *mut core::ffi::c_void,
        );
        if equivalence != 0 {
            *recipe = candidateRecipe;
            return AVIF_RESULT_OK;
        }
        i = i.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifSampleTransformClamp32b(value: i64) -> i32 {
    if value <= i32::MIN as i64 {
        i32::MIN
    } else if value >= i32::MAX as i64 {
        i32::MAX
    } else {
        value as i32
    }
}
unsafe extern "C" fn avifSampleTransformOperation32bOneOperand(
    mut operand: i32,
    operator: u8,
) -> i32 {
    match operator as i32 {
        64 => return avifSampleTransformClamp32b(-(operand as i64)),
        65 => {
            return if operand >= 0 {
                operand
            } else {
                avifSampleTransformClamp32b(-(operand as i64))
            };
        }
        66 => return !operand,
        67 => {
            if operand <= 0 {
                return 0;
            }
            let mut log2: i32 = 0;
            operand >>= 1;
            while operand != 0 {
                operand >>= 1;
                log2 += 1;
            }
            return log2;
        }
        _ => {}
    }
    0
}
unsafe extern "C" fn avifSampleTransformOperation32bTwoOperands(
    leftOperand: i32,
    rightOperand: i32,
    operator: u8,
) -> i32 {
    match operator as i32 {
        128 => {
            return avifSampleTransformClamp32b(leftOperand as i64 + rightOperand as i64);
        }
        129 => {
            return avifSampleTransformClamp32b(leftOperand as i64 - rightOperand as i64);
        }
        130 => {
            return avifSampleTransformClamp32b(leftOperand as i64 * rightOperand as i64);
        }
        131 => {
            return if rightOperand == 0 {
                leftOperand
            } else {
                avifSampleTransformClamp32b(leftOperand as i64 / rightOperand as i64)
            };
        }
        132 => return leftOperand & rightOperand,
        133 => return leftOperand | rightOperand,
        134 => return leftOperand ^ rightOperand,
        135 => {
            if leftOperand == 0 || leftOperand == 1 {
                return leftOperand;
            }
            if leftOperand == -(1) {
                return if rightOperand % 2 == 0 { 1 } else { -(1) };
            }
            if rightOperand == 0 {
                return 1;
            }
            if rightOperand == 1 {
                return leftOperand;
            }
            if rightOperand < 0 {
                return 0;
            }
            let mut result: i64 = leftOperand as i64;
            let mut i: i32 = 1;
            while i < rightOperand {
                result *= leftOperand as i64;
                if result < i32::MIN as i64 || result > i32::MAX as i64 {
                    return if leftOperand > 0 || rightOperand % 2 == 0 {
                        i32::MAX
                    } else {
                        i32::MIN
                    };
                }
                i += 1;
            }
            return result as i32;
        }
        136 => {
            return if leftOperand <= rightOperand {
                leftOperand
            } else {
                rightOperand
            };
        }
        137 => {
            return if leftOperand <= rightOperand {
                rightOperand
            } else {
                leftOperand
            };
        }
        _ => {}
    }
    0
}
unsafe extern "C" fn avifImageApplyExpression32b(
    dstImage: *mut avifImage,
    expression: *const avifSampleTransformExpression,
    inputImageItems: *mut *const avifImage,
    planes: avifPlanesFlags,
    stack: *mut i32,
    stackCapacity: u32,
) -> avifResult {
    let minValue: i32 = 0;
    let maxValue: i32 = ((1) << (*dstImage).depth) - 1;
    let skipColor: avifBool = (planes & AVIF_PLANES_YUV == 0) as i32;
    let skipAlpha: avifBool = (planes & AVIF_PLANES_A == 0) as i32;
    let mut c: i32 = AVIF_CHAN_Y as i32;
    while c <= AVIF_CHAN_A as i32 {
        let alpha: avifBool = (c == AVIF_CHAN_A as i32) as i32;
        if !(skipColor != 0 && alpha == 0 || skipAlpha != 0 && alpha != 0) {
            let planeWidth: u32 = avifImagePlaneWidth(dstImage, c);
            let planeHeight: u32 = avifImagePlaneHeight(dstImage, c);
            let mut y: u32 = 0;
            while y < planeHeight {
                let mut x: u32 = 0;
                while x < planeWidth {
                    let mut stackSize: u32 = 0;
                    let mut t: u32 = 0;
                    while t < (*expression).count {
                        let token: *const avifSampleTransformToken =
                            (*expression).tokens.offset(t as isize);
                        if (*token).type_0 == AVIF_SAMPLE_TRANSFORM_CONSTANT {
                            if (stackSize >= stackCapacity) {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                            let fresh0 = stackSize;
                            stackSize = stackSize.wrapping_add(1);
                            *stack.offset(fresh0 as isize) = (*token).constant;
                        } else if (*token).type_0 == AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX {
                            let image: *const avifImage = *inputImageItems
                                .offset(((*token).inputImageItemIndex as i32 - 1) as isize);
                            let mut row: *const u8 = avifImagePlane(image, c);
                            if row.is_null() {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                            row = row.add(
                                (avifImagePlaneRowBytes(image, c) as usize)
                                    .wrapping_mul(y as usize),
                            );
                            if (stackSize >= stackCapacity) {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                            let fresh1 = stackSize;
                            stackSize = stackSize.wrapping_add(1);
                            *stack.offset(fresh1 as isize) = (if avifImageUsesU16(image) != 0 {
                                *(row as *const u16).offset(x as isize) as i32
                            } else {
                                *row.offset(x as isize) as i32
                            }) as i32;
                        } else if (*token).type_0 == AVIF_SAMPLE_TRANSFORM_NEGATION
                            || (*token).type_0 == AVIF_SAMPLE_TRANSFORM_ABSOLUTE
                            || (*token).type_0 == AVIF_SAMPLE_TRANSFORM_NOT
                            || (*token).type_0 == AVIF_SAMPLE_TRANSFORM_BSR
                        {
                            if (stackSize < 1) {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                            *stack.offset(stackSize.wrapping_sub(1) as isize) =
                                avifSampleTransformOperation32bOneOperand(
                                    *stack.offset(stackSize.wrapping_sub(1) as isize),
                                    (*token).type_0 as u8,
                                );
                        } else {
                            if (stackSize < 2) {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                            *stack.offset(stackSize.wrapping_sub(2) as isize) =
                                avifSampleTransformOperation32bTwoOperands(
                                    *stack.offset(stackSize.wrapping_sub(2) as isize),
                                    *stack.offset(stackSize.wrapping_sub(1) as isize),
                                    (*token).type_0 as u8,
                                );
                            stackSize = stackSize.wrapping_sub(1);
                        }
                        t = t.wrapping_add(1);
                    }
                    if (stackSize != 1) {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    *stack = if *stack < minValue {
                        minValue
                    } else if maxValue < *stack {
                        maxValue
                    } else {
                        *stack
                    };
                    let mut row_0: *mut u8 = avifImagePlane(dstImage, c);
                    if row_0.is_null() {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    row_0 = row_0.add(
                        (avifImagePlaneRowBytes(dstImage, c) as usize).wrapping_mul(y as usize),
                    );
                    if avifImageUsesU16(dstImage) != 0 {
                        *(row_0 as *mut u16).offset(x as isize) = *stack as u16;
                    } else {
                        *row_0.offset(x as isize) = *stack as u8;
                    }
                    x = x.wrapping_add(1);
                }
                y = y.wrapping_add(1);
            }
        }
        c += 1;
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageApplyExpression"
)]
pub unsafe extern "C" fn avifImageApplyExpression(
    dstImage: *mut avifImage,
    bitDepth: avifSampleTransformBitDepth,
    expression: *const avifSampleTransformExpression,
    numInputImageItems: u8,
    inputImageItems: *mut *const avifImage,
    planes: avifPlanesFlags,
) -> avifResult {
    if avifSampleTransformExpressionIsValid(expression, numInputImageItems as u32) == 0 {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let skipColor: avifBool = (planes & AVIF_PLANES_YUV == 0) as i32;
    let skipAlpha: avifBool = (planes & AVIF_PLANES_A == 0) as i32;
    let mut c: i32 = AVIF_CHAN_Y as i32;
    while c <= AVIF_CHAN_A as i32 {
        let alpha: avifBool = (c == AVIF_CHAN_A as i32) as i32;
        if !(skipColor != 0 && alpha == 0 || skipAlpha != 0 && alpha != 0) {
            let planeWidth: u32 = avifImagePlaneWidth(dstImage, c);
            let planeHeight: u32 = avifImagePlaneHeight(dstImage, c);
            let mut i: u32 = 0;
            while i < numInputImageItems as u32 {
                if (avifImagePlaneWidth(*inputImageItems.offset(i as isize), c) != planeWidth) {
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                if (avifImagePlaneHeight(*inputImageItems.offset(i as isize), c) != planeHeight) {
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                i = i.wrapping_add(1);
            }
        }
        c += 1;
    }
    if bitDepth == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32 {
        let stackCapacity: u32 = (*expression).count.wrapping_div(2).wrapping_add(1);
        let stack: *mut i32 =
            avifAlloc((stackCapacity as usize).wrapping_mul(size_of::<i32>())) as *mut i32;
        if stack.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        let result: avifResult = avifImageApplyExpression32b(
            dstImage,
            expression,
            inputImageItems,
            planes,
            stack,
            stackCapacity,
        );
        avifFree(stack as *mut core::ffi::c_void);
        return result;
    }
    AVIF_RESULT_NOT_IMPLEMENTED
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageApplyOperations"
)]
pub unsafe extern "C" fn avifImageApplyOperations(
    dstImage: *mut avifImage,
    bitDepth: avifSampleTransformBitDepth,
    numTokens: u32,
    tokens: *const avifSampleTransformToken,
    numInputImageItems: u8,
    inputImageItems: *mut *const avifImage,
    planes: avifPlanesFlags,
) -> avifResult {
    let mut expression: avifSampleTransformExpression = avifSampleTransformExpression {
        tokens: core::ptr::null_mut(),
        elementSize: 0,
        count: 0,
        capacity: 0,
    };
    if avifArrayCreate(
        &mut expression as *mut avifSampleTransformExpression as *mut core::ffi::c_void,
        size_of::<avifSampleTransformToken>() as u32,
        numTokens,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let mut t: u32 = 0;
    while t < numTokens {
        let token: *mut avifSampleTransformToken = avifArrayPush(
            &mut expression as *mut avifSampleTransformExpression as *mut core::ffi::c_void,
        ) as *mut avifSampleTransformToken;
        if token.is_null() {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        *token = *tokens.offset(t as isize);
        t = t.wrapping_add(1);
    }
    let result: avifResult = avifImageApplyExpression(
        dstImage,
        bitDepth,
        &expression,
        numInputImageItems,
        inputImageItems,
        planes,
    );
    avifArrayDestroy(
        &mut expression as *mut avifSampleTransformExpression as *mut core::ffi::c_void,
    );
    result
}
