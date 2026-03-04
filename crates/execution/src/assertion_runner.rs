use apiclient_core::models::assertion::{
    Assertion, AssertionResult, AssertionSource, Comparison,
};
use crate::rest::RestResponse;
use jsonpath_rust::JsonPath;

pub fn run_assertions(
    assertions: &[Assertion],
    response: &RestResponse,
) -> Vec<AssertionResult> {
    assertions
        .iter()
        .map(|assertion| evaluate_assertion(assertion, response))
        .collect()
}

fn evaluate_assertion(assertion: &Assertion, response: &RestResponse) -> AssertionResult {
    match &assertion.source {
        AssertionSource::StatusCode => evaluate_status_code(assertion, response),
        AssertionSource::Body => evaluate_body(assertion, response),
        AssertionSource::Header => evaluate_header(assertion, response),
        AssertionSource::ResponseTime => evaluate_response_time(assertion, response),
    }
}

fn evaluate_status_code(assertion: &Assertion, response: &RestResponse) -> AssertionResult {
    let actual = response.status as i64;
    let expected = assertion.target.as_i64().unwrap_or(-1);

    let passed = match assertion.comparison {
        Comparison::Equals => actual == expected,
        Comparison::NotEquals => actual != expected,
        Comparison::GreaterThan => actual > expected,
        Comparison::LessThan => actual < expected,
        _ => false,
    };

    AssertionResult {
        description: assertion.description.clone(),
        passed,
        actual_value: Some(actual.to_string()),
        error: if passed {
            None
        } else {
            Some(format!(
                "Expected {} {:?} {}",
                actual, assertion.comparison, expected
            ))
        },
    }
}


fn evaluate_body(assertion: &Assertion, response: &RestResponse) -> AssertionResult {
    let body_text = match &response.body_text {
        Some(text) => text,
        None => {
            return AssertionResult {
                description: assertion.description.clone(),
                passed: false,
                actual_value: None,
                error: Some("Response body is not text".into()),
            };
        }
    };

    let body_json: serde_json::Value = match serde_json::from_str(body_text) {
        Ok(v) => v,
        Err(_) => return evaluate_text_body(assertion, body_text),
    };

    let jsonpath = match &assertion.path {
        Some(p) => p,
        None => {
            return AssertionResult {
                description: assertion.description.clone(),
                passed: false,
                actual_value: None,
                error: Some("Body assertion requires a JSONPath expression".into()),
            };
        }
    };

    let jp = match JsonPath::try_from(jsonpath.as_str()) {
		Ok(jp) => jp,
		Err(e) => {
			return AssertionResult {
				description: assertion.description.clone(),
				passed: false,
				actual_value: None,
				error: Some(format!("Invalid JSONPath: {}", e)),
			};
		}
	};

    let result_value = jp.find(&body_json);

    let passed = match &assertion.comparison {
		Comparison::Exists => !result_value.is_null(),
		Comparison::NotExists => result_value.is_null(),
		Comparison::Equals => result_value == assertion.target,
		Comparison::NotEquals => result_value != assertion.target,
		Comparison::Contains => {
			let actual_str = result_value.as_str().unwrap_or("");
			let expected_str = assertion.target.as_str().unwrap_or("");
			actual_str.contains(expected_str)
		}
		Comparison::GreaterThan => {
			let actual_num = result_value.as_f64().unwrap_or(0.0);
			let expected_num = assertion.target.as_f64().unwrap_or(0.0);
			actual_num > expected_num
		}
		Comparison::LessThan => {
			let actual_num = result_value.as_f64().unwrap_or(0.0);
			let expected_num = assertion.target.as_f64().unwrap_or(0.0);
			actual_num < expected_num
		}
		_ => false,
	};

    AssertionResult {
        description: assertion.description.clone(),
        passed,
        actual_value: Some(result_value.to_string()),
        error: if passed {
            None
        } else {
            Some(format!(
                "JSONPath {} returned {}, expected {:?} {:?}",
                jsonpath, result_value, assertion.comparison, assertion.target
            ))
        },
    }
}

fn evaluate_text_body(assertion: &Assertion, body: &str) -> AssertionResult {
    let expected = assertion.target.as_str().unwrap_or("");

    let passed = match &assertion.comparison {
        Comparison::Contains => body.contains(expected),
        Comparison::NotContains => !body.contains(expected),
        _ => false,
    };

    AssertionResult {
        description: assertion.description.clone(),
        passed,
        actual_value: Some(format!("({} bytes)", body.len())),
        error: if passed {
            None
        } else {
            Some("Text body assertion failed".into())
        },
    }
}

fn evaluate_header(assertion: &Assertion, response: &RestResponse) -> AssertionResult {
    let header_name = match &assertion.path {
        Some(name) => name.to_lowercase(),
        None => {
            return AssertionResult {
                description: assertion.description.clone(),
                passed: false,
                actual_value: None,
                error: Some("Header assertion requires header name".into()),
            };
        }
    };

    let header_value = response
        .headers
        .iter()
        .find(|(k, _)| k.to_lowercase() == header_name)
        .map(|(_, v)| v.as_str());

    let passed = match (&assertion.comparison, header_value) {
        (Comparison::Exists, Some(_)) => true,
        (Comparison::NotExists, None) => true,
        (Comparison::Equals, Some(actual)) => {
            actual == assertion.target.as_str().unwrap_or("")
        }
        (Comparison::Contains, Some(actual)) => {
            actual.contains(assertion.target.as_str().unwrap_or(""))
        }
        _ => false,
    };

    AssertionResult {
        description: assertion.description.clone(),
        passed,
        actual_value: header_value.map(String::from),
        error: if passed {
            None
        } else {
            Some(format!("Header '{}' assertion failed", header_name))
        },
    }
}

fn evaluate_response_time(assertion: &Assertion, response: &RestResponse) -> AssertionResult {
    let actual = response.elapsed_ms as f64;
    let expected = assertion.target.as_f64().unwrap_or(0.0);

    let passed = match assertion.comparison {
        Comparison::LessThan => actual < expected,
        Comparison::GreaterThan => actual > expected,
        Comparison::Equals => (actual - expected).abs() < 1.0,
        _ => false,
    };

    AssertionResult {
        description: assertion.description.clone(),
        passed,
        actual_value: Some(format!("{}ms", actual)),
        error: if passed {
            None
        } else {
            Some(format!(
                "Response time {}ms did not satisfy {:?} {}ms",
                actual, assertion.comparison, expected
            ))
        },
    }
}