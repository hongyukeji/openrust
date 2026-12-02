/// 为一个或多个字段添加业务错误，并沿验证错误管线返回。
///
/// 字段支持标识符和字符串表达式。多个消息按声明顺序加入同一字段。
#[macro_export]
macro_rules! invalid {
    (@entries $errors:ident;) => {};
    (@entries $errors:ident; $field:ident => $($tail:tt)+) => {
        $crate::invalid!(@messages $errors; stringify!($field); $($tail)+)
    };
    (@entries $errors:ident; $field:expr => $($tail:tt)+) => {
        $crate::invalid!(@messages $errors; $field; $($tail)+)
    };
    (@messages $errors:ident; $field:expr; [$($message:expr),+ $(,)?] $(, $($tail:tt)*)?) => {
        {
            let field: ::std::string::String = ($field).into();
            $($errors.add(field.as_str(), $message);)+
        }
        $($crate::invalid!(@entries $errors; $($tail)*);)?
    };
    (@messages $errors:ident; $field:expr; $message:expr $(, $($tail:tt)*)?) => {
        $errors.add($field, $message);
        $($crate::invalid!(@entries $errors; $($tail)*);)?
    };
    ($($entry:tt)+) => {{
        let mut errors = $crate::support::MessageBag::default();
        $crate::invalid!(@entries errors; $($entry)+);
        let exception = $crate::validation::ValidationException::new(errors);
        return Err($crate::validation::ValidationError::Invalid(::std::boxed::Box::new(exception)).into());
    }};
}
