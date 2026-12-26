use crate::domain::RuleId;

pub(crate) fn intent(id: RuleId) -> &'static str {
    match id {
        RuleId::Cg001 => "Limit nested control flow in Python functions.",
        RuleId::Cc001 => "Keep decision paths easy to test.",
        RuleId::Fn001 => "Keep functions short enough to review.",
        RuleId::Pa001 => "Keep function inputs easy to distinguish.",
        RuleId::RustUnwrap => "Avoid unexpected panics from unchecked unwrap calls.",
        RuleId::PytestRaises => "Avoid tests passing on unrelated exceptions.",
        RuleId::PythonPass => "Avoid losing failures in pass-only exception handlers.",
        RuleId::TypescriptCatch => "Avoid silently discarding errors in empty catch blocks.",
    }
}

pub(crate) fn guidance(id: RuleId) -> &'static str {
    match id {
        RuleId::Cg001 => "Consider guard clauses or extract independent nested decisions.",
        RuleId::Cc001 => "Simplify branching or split independent responsibilities.",
        RuleId::Fn001 => "Extract cohesive operations into named functions.",
        RuleId::Pa001 => "Group related inputs where they form a coherent value.",
        RuleId::RustUnwrap => {
            "Review failure assumptions and handle missing values where appropriate."
        }
        RuleId::PytestRaises => "Assert the specific exception the operation should raise.",
        RuleId::PythonPass => {
            "Check the intended exception types and handle or propagate failures."
        }
        RuleId::TypescriptCatch => "Review the recovery path or propagate the error.",
    }
}

pub(crate) struct Explanation {
    pub detection: &'static str,
    pub example: &'static str,
    pub limitations: &'static str,
}

pub(crate) fn explain(id: RuleId) -> Explanation {
    match id {
        RuleId::Cg001 => Explanation {
            detection: "Complexipy Python function cognitive_complexity",
            example: "Two nested if statements score 3. Two flat ones score 2.",
            limitations: "Engine-specific estimate. Nested definitions can contribute to the enclosing function. Module-level code is excluded.",
        },
        RuleId::Cc001 => Explanation {
            detection: "Function cyclomatic complexity, ccn",
            example: "Each additional independent branch can add a path.",
            limitations: "Lizard estimates decision paths. Language constructs vary.",
        },
        RuleId::Fn001 => Explanation {
            detection: "Non-comment lines per function, nloc",
            example: "A long sequence of setup, parsing and output in one function.",
            limitations: "NLOC excludes blank and comment-only lines. A long function may be cohesive.",
        },
        RuleId::Pa001 => Explanation {
            detection: "Function parameter count, parameters",
            example: "A function taking separate address fields and shipping options.",
            limitations: "Language-specific syntax can affect counts. Generated signatures may be fixed.",
        },
        RuleId::RustUnwrap => Explanation {
            detection: "A zero-argument .unwrap() method call.",
            example: "value.unwrap() matches. value.unwrap_or(0) does not.",
            limitations: "No type resolution or macro expansion. Test assertions can match.",
        },
        RuleId::PytestRaises => Explanation {
            detection: "A pytest.raises(Exception) call with one positional argument.",
            example: "pytest.raises(Exception) matches. pytest.raises(KeyError) does not.",
            limitations: "An intentional broad assertion or shadowed pytest can match. Aliases and extra arguments are missed.",
        },
        RuleId::PythonPass => Explanation {
            detection: "An except block containing only pass statements and optional comments.",
            example: "except KeyError: pass matches. except KeyError: raise does not.",
            limitations: "Intentional ignores can match. Other ways to discard errors may be missed.",
        },
        RuleId::TypescriptCatch => Explanation {
            detection: "A catch block with only whitespace between its braces.",
            example: "catch {} matches. catch (e) { throw e } does not.",
            limitations: "Commented blocks and TSX are outside this check.",
        },
    }
}
