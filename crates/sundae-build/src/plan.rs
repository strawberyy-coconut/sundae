use std::collections::HashMap;
use std::fmt;

use globset::{GlobBuilder, GlobMatcher};

use crate::config::{Config, Hook};

/// Hooks ordered for execution after dependency resolution.
#[derive(Clone, Debug, Default)]
pub struct HookPlan {
    hooks: Vec<Hook>,
}

impl HookPlan {
    /// Hooks in execution order.
    pub fn hooks(&self) -> &[Hook] {
        &self.hooks
    }

    /// Consume the plan and return the ordered hooks.
    pub fn into_hooks(self) -> Vec<Hook> {
        self.hooks
    }

    /// Number of hooks in the plan.
    pub fn len(&self) -> usize {
        self.hooks.len()
    }

    /// Whether the plan has no hooks.
    pub fn is_empty(&self) -> bool {
        self.hooks.is_empty()
    }
}

/// A hook ordering or pattern error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanError {
    /// A watch pattern could not be compiled.
    InvalidPattern {
        /// The hook declaring the pattern.
        hook: String,
        /// The invalid pattern text.
        pattern: String,
        /// The glob diagnostic.
        message: String,
    },
    /// Two hooks declared the same normalized output path.
    DuplicateOutput {
        /// The normalized output path.
        output: String,
        /// The first hook declaring it.
        first_hook: String,
        /// The second hook declaring it.
        second_hook: String,
    },
    /// The hook dependency graph contains a cycle.
    Cycle {
        /// Hook names along the cycle, with the start name repeated at the end.
        chain: Vec<String>,
    },
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPattern {
                hook,
                pattern,
                message,
            } => write!(
                f,
                "hook `{hook}` has invalid watch pattern `{pattern}`: {message}"
            ),
            Self::DuplicateOutput {
                output,
                first_hook,
                second_hook,
            } => write!(
                f,
                "hook `{second_hook}` declares output `{output}` already declared by hook `{first_hook}`"
            ),
            Self::Cycle { chain } => {
                write!(f, "hook dependency cycle: {}", chain.join(" -> "))
            }
        }
    }
}

impl std::error::Error for PlanError {}

/// Plan hooks applicable to `target` in dependency order.
pub fn plan_for_target(config: &Config, target: &str) -> Result<HookPlan, PlanError> {
    let hooks: Vec<Hook> = config
        .hooks
        .iter()
        .filter(|hook| hook.applies_to(target))
        .cloned()
        .collect();
    plan_hooks(&hooks)
}

/// Order hooks by their declared input/output dependencies.
pub fn plan_hooks(hooks: &[Hook]) -> Result<HookPlan, PlanError> {
    validate_unique_outputs(hooks)?;

    let count = hooks.len();
    let matchers = build_matchers(hooks)?;

    let mut edges: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut indegree = vec![0usize; count];

    for consumer in 0..count {
        for producer in 0..count {
            if producer == consumer {
                continue;
            }
            let depends = hooks[producer].outputs.iter().any(|output| {
                matchers[consumer]
                    .iter()
                    .any(|entry| overlaps(output, &entry.prefix, &entry.matcher))
            });
            if depends {
                edges[producer].push(consumer);
                indegree[consumer] += 1;
            }
        }
    }

    let mut ordered_indices = Vec::with_capacity(count);
    let mut remaining_indegree = indegree.clone();
    let mut used = vec![false; count];

    for _ in 0..count {
        let Some(next) = (0..count).find(|&index| !used[index] && remaining_indegree[index] == 0)
        else {
            break;
        };
        used[next] = true;
        ordered_indices.push(next);
        for &target in &edges[next] {
            remaining_indegree[target] -= 1;
        }
    }

    if ordered_indices.len() != count {
        let on_cycle: Vec<bool> = used.iter().map(|used| !used).collect();
        let indices = find_cycle(&edges, &on_cycle);
        let chain = indices
            .into_iter()
            .map(|index| hooks[index].name.clone())
            .collect();
        return Err(PlanError::Cycle { chain });
    }

    Ok(HookPlan {
        hooks: ordered_indices
            .into_iter()
            .map(|index| hooks[index].clone())
            .collect(),
    })
}

fn validate_unique_outputs(hooks: &[Hook]) -> Result<(), PlanError> {
    let mut owners: HashMap<&str, &str> = HashMap::new();
    for hook in hooks {
        for output in &hook.outputs {
            if let Some(first_hook) = owners.insert(output.as_str(), hook.name.as_str()) {
                return Err(PlanError::DuplicateOutput {
                    output: output.clone(),
                    first_hook: first_hook.to_owned(),
                    second_hook: hook.name.clone(),
                });
            }
        }
    }
    Ok(())
}

struct WatchEntry {
    prefix: String,
    matcher: GlobMatcher,
}

fn build_matchers(hooks: &[Hook]) -> Result<Vec<Vec<WatchEntry>>, PlanError> {
    let mut all = Vec::with_capacity(hooks.len());
    for hook in hooks {
        let mut matchers = Vec::with_capacity(hook.watch.len());
        for pattern in &hook.watch {
            let glob = GlobBuilder::new(pattern)
                .literal_separator(true)
                .build()
                .map_err(|error| PlanError::InvalidPattern {
                    hook: hook.name.clone(),
                    pattern: pattern.clone(),
                    message: error.to_string(),
                })?;
            matchers.push(WatchEntry {
                prefix: static_prefix(pattern).to_owned(),
                matcher: glob.compile_matcher(),
            });
        }
        all.push(matchers);
    }
    Ok(all)
}

fn overlaps(output: &str, prefix: &str, matcher: &GlobMatcher) -> bool {
    if matcher.is_match(output) {
        return true;
    }
    let prefix = prefix.trim_end_matches('/');
    if prefix.is_empty() {
        // A pattern starting with a wildcard may match anywhere.
        return true;
    }
    output == prefix
        || output.starts_with(&format!("{prefix}/"))
        || prefix.starts_with(&format!("{output}/"))
}

fn static_prefix(pattern: &str) -> &str {
    match pattern.find(['*', '?', '[', '{']) {
        Some(index) => &pattern[..index],
        None => pattern,
    }
}

fn find_cycle(edges: &[Vec<usize>], remaining: &[bool]) -> Vec<usize> {
    fn visit(
        node: usize,
        edges: &[Vec<usize>],
        remaining: &[bool],
        state: &mut [u8],
        stack: &mut Vec<usize>,
    ) -> Option<Vec<usize>> {
        state[node] = 1;
        stack.push(node);
        for &next in &edges[node] {
            if !remaining[next] {
                continue;
            }
            if state[next] == 1 {
                let start = stack
                    .iter()
                    .position(|&item| item == next)
                    .expect("visiting node is on the stack");
                let mut cycle = stack[start..].to_vec();
                cycle.push(next);
                return Some(cycle);
            }
            if state[next] == 0
                && let Some(cycle) = visit(next, edges, remaining, state, stack)
            {
                return Some(cycle);
            }
        }
        stack.pop();
        state[node] = 2;
        None
    }

    let mut state = vec![0u8; edges.len()];
    let mut stack = Vec::new();
    for node in 0..edges.len() {
        if remaining[node]
            && state[node] == 0
            && let Some(cycle) = visit(node, edges, remaining, &mut state, &mut stack)
        {
            return cycle;
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook(name: &str, watch: &[&str], outputs: &[&str]) -> Hook {
        Hook {
            name: name.to_owned(),
            targets: None,
            watch: watch.iter().map(|value| (*value).to_owned()).collect(),
            outputs: outputs.iter().map(|value| (*value).to_owned()).collect(),
            build: vec!["true".to_owned()],
            dev: None,
            shell: false,
        }
    }

    fn names(plan: &HookPlan) -> Vec<&str> {
        plan.hooks().iter().map(|hook| hook.name.as_str()).collect()
    }

    #[test]
    fn producers_run_before_consumers() {
        let hooks = [
            hook("consumer", &["assets/gen/icons/*.png"], &["final.txt"]),
            hook("producer", &[], &["assets/gen/icons"]),
            hook("independent", &[], &["other.txt"]),
        ];
        let plan = plan_hooks(&hooks).unwrap();
        assert_eq!(names(&plan), ["producer", "consumer", "independent"]);
    }

    #[test]
    fn declaration_order_is_the_tie_breaker() {
        let hooks = [
            hook("a", &[], &["a.txt"]),
            hook("b", &[], &["b.txt"]),
            hook("c", &[], &["c.txt"]),
        ];
        assert_eq!(names(&plan_hooks(&hooks).unwrap()), ["a", "b", "c"]);
    }

    #[test]
    fn dependency_chains_are_sorted_transitively() {
        let hooks = [
            hook("c", &["b/out.txt"], &["c/out.txt"]),
            hook("b", &["a/out.txt"], &["b/out.txt"]),
            hook("a", &[], &["a/out.txt"]),
        ];
        assert_eq!(names(&plan_hooks(&hooks).unwrap()), ["a", "b", "c"]);
    }

    #[test]
    fn glob_and_directory_watchers_detect_output_overlap() {
        let hooks = [
            hook("watcher", &["assets/**/*.png"], &[]),
            hook("writer", &[], &["assets/img.png"]),
        ];
        assert_eq!(names(&plan_hooks(&hooks).unwrap()), ["writer", "watcher"]);

        let hooks = [
            hook("watcher", &["assets/generated/icons/**"], &[]),
            hook("writer", &[], &["assets/generated/icons"]),
        ];
        assert_eq!(names(&plan_hooks(&hooks).unwrap()), ["writer", "watcher"]);
    }

    #[test]
    fn cycles_report_the_hook_chain() {
        let hooks = [
            hook("a", &["b/out.txt"], &["a/out.txt"]),
            hook("b", &["a/out.txt"], &["b/out.txt"]),
        ];
        let error = plan_hooks(&hooks).unwrap_err();
        assert_eq!(
            error,
            PlanError::Cycle {
                chain: vec!["a".to_owned(), "b".to_owned(), "a".to_owned()]
            }
        );
        assert_eq!(error.to_string(), "hook dependency cycle: a -> b -> a");
    }

    #[test]
    fn duplicate_outputs_are_rejected() {
        let hooks = [
            hook("a", &[], &["assets/gen"]),
            hook("b", &[], &["assets/gen"]),
        ];
        assert!(matches!(
            plan_hooks(&hooks),
            Err(PlanError::DuplicateOutput { .. })
        ));
    }

    #[test]
    fn target_filtering_happens_before_planning() {
        let config = Config::parse(
            r#"
[[hooks]]
name = "web-only"
targets = ["web"]
watch = ["native-out.txt"]
outputs = ["web-out.txt"]
build = ["true"]

[[hooks]]
name = "native-only"
targets = ["native"]
watch = []
outputs = ["native-out.txt"]
build = ["true"]

[[hooks]]
name = "native-consumer"
targets = ["native"]
watch = ["native-out.txt"]
outputs = ["native-final.txt"]
build = ["true"]
"#,
        )
        .unwrap();

        let web = plan_for_target(&config, "web").unwrap();
        assert_eq!(names(&web), ["web-only"]);

        let native = plan_for_target(&config, "native").unwrap();
        assert_eq!(names(&native), ["native-only", "native-consumer"]);
    }
}
