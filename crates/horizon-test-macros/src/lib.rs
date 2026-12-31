//! Conditional `#[test]` procedural macro used to skip `#[ignore = "daily"]` tests during fast
//! CI builds when `HORIZON_SKIP_DAILY_TESTS=1` is set (see `build.rs`).
//!
//! Daily tests are still type-checked when skipped; if executed directly, they fail with a clear
//! message explaining how to enable them.
#![forbid(unsafe_code)]

use proc_macro::{Delimiter, Group, TokenStream, TokenTree};

const SKIP_MSG: &str = "::core::panic!(\"this build left the daily tests out: set HORIZON_SKIP_DAILY_TESTS=0 to build and run them\")";

/// Acts as the standard `#[test]`, or replaces a plain `#[ignore = "daily"] fn name() {}` with an
/// ignored stand-in that still type-checks the original body when `cfg(skip_daily_tests)` is set.
///
/// ```compile_fail,test_harness
/// #[horizon_test_macros::test]
/// #[ignore = "daily"]
/// fn takes_an_argument(_: i32) {}
/// ```
///
/// ```compile_fail,test_harness
/// #[horizon_test_macros::test]
/// #[ignore = "daily"]
/// fn returns_a_number() -> u32 {
///     0
/// }
/// ```
///
/// ```compile_fail,test_harness
/// #[horizon_test_macros::test]
/// #[ignore = "daily"]
/// #[should_panic]
/// fn panics_and_never_returns() -> ! {
///     panic!()
/// }
/// ```
///
/// ```compile_fail,test_harness
/// #[horizon_test_macros::test]
/// #[ignore = "daily"]
/// #[cfg_attr(all(), should_panic)]
/// fn panics_with_a_result() -> Result<(), String> {
///     panic!()
/// }
/// ```
///
/// ```test_harness
/// #[horizon_test_macros::test]
/// #[ignore = "daily"]
/// #[should_panic]
/// extern "C-unwind" fn panics_with_another_abi() {
///     panic!()
/// }
/// ```
///
/// ```test_harness
/// #[horizon_test_macros::test]
/// #[ignore = "daily"]
/// fn returns_an_impl_trait() -> Result<impl std::process::Termination, String> {
///     Ok(())
/// }
/// ```
#[proc_macro_attribute]
pub fn test(_attr: TokenStream, item: TokenStream) -> TokenStream {
    if cfg!(skip_daily_tests)
        && let Some(stub) = build_daily_stub(item.clone())
    {
        return stub;
    }
    let mut output = parse_tokens("#[::core::prelude::v1::test]");
    output.extend(item);
    output
}

fn parse_tokens(source: &str) -> TokenStream {
    source.parse().expect("static macro tokens must parse")
}

/// Scans leading attributes and forwards only `cfg`/`allow`/`expect`/`doc`, verifying there is
/// exactly one `#[ignore = "daily"]` attribute and rejecting any other attribute.
fn scan_attributes(
    iter: &mut std::iter::Peekable<proc_macro::token_stream::IntoIter>,
) -> Option<(bool, TokenStream)> {
    let mut is_daily = false;
    let mut forwarded = TokenStream::new();

    while iter
        .peek()
        .is_some_and(|tt| matches!(tt, TokenTree::Punct(p) if p.as_char() == '#'))
    {
        let hash = iter.next()?;
        let body = iter.next()?;
        let TokenTree::Group(group) = &body else {
            return None;
        };
        if group.delimiter() != Delimiter::Bracket {
            return None;
        }
        let parts: Vec<String> = group.stream().into_iter().map(|t| t.to_string()).collect();
        match parts.first().map(String::as_str) {
            Some("ignore")
                if !is_daily && parts.get(1..) == Some(&["=".into(), "\"daily\"".into()]) =>
            {
                is_daily = true;
            }
            Some("cfg" | "allow" | "expect" | "doc") => {
                forwarded.extend([hash, body]);
            }
            _ => return None,
        }
    }

    Some((is_daily, forwarded))
}

fn build_daily_stub(item: TokenStream) -> Option<TokenStream> {
    let mut iter = item.into_iter().peekable();
    let (is_daily, forwarded_attrs) = scan_attributes(&mut iter)?;
    if !is_daily {
        return None;
    }

    let fn_tokens: Vec<TokenTree> = iter.collect();
    let [
        TokenTree::Ident(kw),
        name @ TokenTree::Ident(_),
        params @ TokenTree::Group(param_group),
        TokenTree::Group(body_group),
    ] = fn_tokens.as_slice()
    else {
        return None;
    };

    if kw.to_string() != "fn"
        || param_group.delimiter() != Delimiter::Parenthesis
        || !param_group.stream().is_empty()
        || body_group.delimiter() != Delimiter::Brace
    {
        return None;
    }

    let mut stub = parse_tokens("#[::core::prelude::v1::test] #[ignore = \"daily\"]");
    stub.extend(forwarded_attrs);
    stub.extend(parse_tokens("fn"));
    stub.extend([name.clone(), params.clone()]);

    let mut inner = parse_tokens("#[allow(dead_code)]");
    inner.extend(fn_tokens);
    inner.extend(parse_tokens(SKIP_MSG));
    stub.extend([TokenTree::Group(Group::new(Delimiter::Brace, inner))]);
    Some(stub)
}
