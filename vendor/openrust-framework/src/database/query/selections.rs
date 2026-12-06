use super::Column;

/// 可用于 `select` 和 `add_select` 的同类型迭代项或异构元组。
///
/// `Kind` 由调用自动推断。迭代项沿用其原类型，元组使用各项的类型。
#[diagnostic::on_unimplemented(
    message = "`{Self}` 不能用作查询投影",
    label = "应传入列的迭代项或由列和表达式组成的元组"
)]
pub trait IntoSelections<Kind> {
    /// 按输入顺序转换各投影项。
    fn into_selections(self) -> Vec<Column>;
}

impl<I, C> IntoSelections<C> for I
where
    I: IntoIterator<Item = C>,
    C: Into<Column>,
{
    fn into_selections(self) -> Vec<Column> {
        self.into_iter().map(Into::into).collect()
    }
}

macro_rules! selection_tuples {
    ($(($($item:ident $index:tt),+)),+ $(,)?) => {$(
        impl<$($item: Into<Column>),+> IntoSelections<($($item,)+)> for ($($item,)+) {
            fn into_selections(self) -> Vec<Column> {
                vec![$(self.$index.into()),+]
            }
        }
    )+};
}

selection_tuples!(
    (A 0),
    (A 0, B 1),
    (A 0, B 1, C 2),
    (A 0, B 1, C 2, D 3),
    (A 0, B 1, C 2, D 3, E 4),
    (A 0, B 1, C 2, D 3, E 4, F 5),
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6),
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7),
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8),
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9),
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10),
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11),
);
