// Author: Julian Bolivar
// Version: 4.1.0
// Date: 2026-09-12

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt;
use std::sync::LazyLock;

/// Zero-width Unicode character pattern (category Cf) shared across modules.
///
/// Matches soft hyphens, Arabic markers, zero-width spaces, directional marks,
/// byte order marks, and other invisible formatting characters. **Nothing in this crate uses
/// it** — see the deprecation note below. Prefer [`crate::validate::clean_title`].
///
/// # Deprecation
///
/// This constant is retained for external consumers that depend on it. Internal
/// code uses [`crate::validate::clean_title`] which applies a different (updated)
/// character set aligned with the upstream Python implementation.
#[deprecated(
    since = "0.2.0",
    note = "use `magi_core::validate::clean_title` for current behavior; \
            `ZERO_WIDTH_PATTERN` covers a different character set and is retained \
            for legacy callers only"
)]
pub static ZERO_WIDTH_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        "[\u{00AD}\u{0600}-\u{0605}\u{061C}\u{06DD}\u{070F}\u{08E2}\u{180E}\
         \u{200B}-\u{200F}\u{202A}-\u{202E}\u{2060}-\u{2064}\u{2066}-\u{206F}\
         \u{FEFF}\u{FFF9}-\u{FFFB}]",
    )
    .expect("zero-width regex is valid")
});

/// An agent's judgment on the analyzed content.
///
/// Serializes as lowercase (`"approve"`, `"reject"`, `"conditional"`).
/// Display outputs uppercase (`"APPROVE"`, `"REJECT"`, `"CONDITIONAL"`).
/// # Stability — deliberately CLOSED
///
/// `Verdict` does **not** carry `#[non_exhaustive]`, and that is a decision, not
/// an oversight: it is a closed domain. If it ever grew, we **want** the
/// compiler to break consumers so they revisit their consensus logic, rather
/// than have a silent `_ => ...` treat the new case as "anything else".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// The agent approves the content.
    Approve,
    /// The agent rejects the content.
    Reject,
    /// The agent approves with conditions; counts as approval for the
    /// effective vote count.
    Conditional,
}

impl Verdict {
    /// Returns the numeric weight for consensus score computation.
    ///
    /// - `Approve` => `+1.0`
    /// - `Reject` => `-1.0`
    /// - `Conditional` => `+0.5`
    pub fn weight(&self) -> f64 {
        match self {
            Verdict::Approve => 1.0,
            Verdict::Reject => -1.0,
            Verdict::Conditional => 0.5,
        }
    }

    /// Maps the verdict to its effective binary form for the effective vote
    /// count.
    ///
    /// `Conditional` maps to `Approve`; others are identity.
    pub fn effective(&self) -> Verdict {
        match self {
            Verdict::Approve | Verdict::Conditional => Verdict::Approve,
            Verdict::Reject => Verdict::Reject,
        }
    }
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Verdict::Approve => write!(f, "APPROVE"),
            Verdict::Reject => write!(f, "REJECT"),
            Verdict::Conditional => write!(f, "CONDITIONAL"),
        }
    }
}

/// Severity level of a finding reported by an agent.
///
/// Ordering: `Critical > Warning > Info`.
/// Serializes as lowercase (`"critical"`, `"warning"`, `"info"`).
/// # Stability — deliberately CLOSED
///
/// No `#[non_exhaustive]`: a closed domain, like [`Verdict`]. A new variant
/// **should** break exhaustive matches so consumers revisit their logic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Highest severity — blocks approval.
    Critical,
    /// Medium severity — warrants attention.
    Warning,
    /// Low severity — informational only.
    Info,
}

impl Severity {
    /// Returns a short icon string for report formatting.
    ///
    /// - `Critical` => `"[!!!]"`
    /// - `Warning` => `"[!!]"`
    /// - `Info` => `"[i]"`
    pub fn icon(&self) -> &'static str {
        match self {
            Severity::Critical => "[!!!]",
            Severity::Warning => "[!!]",
            Severity::Info => "[i]",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Severity::Critical => write!(f, "CRITICAL"),
            Severity::Warning => write!(f, "WARNING"),
            Severity::Info => write!(f, "INFO"),
        }
    }
}

impl PartialOrd for Severity {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Severity {
    fn cmp(&self, other: &Self) -> Ordering {
        fn rank(s: &Severity) -> u8 {
            match s {
                Severity::Info => 0,
                Severity::Warning => 1,
                Severity::Critical => 2,
            }
        }
        rank(self).cmp(&rank(other))
    }
}

/// Analysis mode that determines agent perspectives.
///
/// Serializes as kebab-case (`"code-review"`, `"design"`, `"analysis"`).
/// # Stability — deliberately CLOSED
///
/// No `#[non_exhaustive]`: a closed domain, like [`Verdict`]. A new mode
/// **should** break exhaustive matches so consumers revisit their logic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Source code review perspective.
    CodeReview,
    /// Architecture and design perspective.
    Design,
    /// General analysis perspective.
    Analysis,
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Mode::CodeReview => write!(f, "code-review"),
            Mode::Design => write!(f, "design"),
            Mode::Analysis => write!(f, "analysis"),
        }
    }
}

/// Identifies one of the three MAGI agents.
///
/// Ordering is alphabetical (`Balthasar < Caspar < Melchior`) so that every
/// `BTreeMap`/`BTreeSet` keyed by agent — `votes`, `retried_agents`,
/// `failed_agents` — iterates and serializes in a deterministic order.
/// Serializes as lowercase (`"melchior"`, `"balthasar"`, `"caspar"`).
/// # Stability — deliberately CLOSED
///
/// No `#[non_exhaustive]`: a closed domain, like [`Verdict`]. The MAGI trio is
/// fixed; a new agent **should** break exhaustive matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentName {
    /// The Scientist — innovative, research-oriented perspective.
    Melchior,
    /// The Pragmatist — practical, engineering-oriented perspective.
    Balthasar,
    /// The Critic — skeptical, risk-oriented perspective.
    Caspar,
}

impl AgentName {
    /// Returns the agent's analytical role title.
    ///
    /// - `Melchior` => `"Scientist"`
    /// - `Balthasar` => `"Pragmatist"`
    /// - `Caspar` => `"Critic"`
    pub fn title(&self) -> &'static str {
        match self {
            AgentName::Melchior => "Scientist",
            AgentName::Balthasar => "Pragmatist",
            AgentName::Caspar => "Critic",
        }
    }

    /// Returns the agent's proper name as a string.
    pub fn display_name(&self) -> &'static str {
        match self {
            AgentName::Melchior => "Melchior",
            AgentName::Balthasar => "Balthasar",
            AgentName::Caspar => "Caspar",
        }
    }
}

impl PartialOrd for AgentName {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for AgentName {
    fn cmp(&self, other: &Self) -> Ordering {
        self.display_name().cmp(other.display_name())
    }
}

/// A single finding reported by an agent during analysis.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Finding {
    /// Severity level of this finding.
    pub severity: Severity,
    /// Short title describing the finding.
    pub title: String,
    /// Detailed explanation of the finding.
    pub detail: String,
    /// Repo-relative path **as reported by the agent** when it located the
    /// finding (code-review). `None` otherwise. **Not verified against any
    /// source** — a hallucinated path is carried verbatim. Run a consumer-side
    /// diff guard before trusting it.
    #[serde(default, deserialize_with = "crate::finding_id::de_opt_file")]
    pub file: Option<String>,
    /// 1-based line number **as reported by the agent**; `None` otherwise.
    /// Unverified (see `file`). Fail-soft on deserialization.
    #[serde(default, deserialize_with = "crate::finding_id::de_opt_line")]
    pub line: Option<u32>,
    /// Finding category; `Other` when absent/unknown. Fail-soft + normalized.
    #[serde(default, deserialize_with = "crate::finding_id::de_category")]
    pub category: Category,
    /// The single line of code this finding objects to, **as the agent reported
    /// it**, so a consumer can check that the finding talks about the code at
    /// `line`. `None` when the agent did not quote, or quoted something unusable:
    /// not a string, empty, more than one line, or longer than 500 characters.
    ///
    /// **Not verified** against any source, like `file` and `line`, and never
    /// transformed: no trimming, no whitespace or invisible-character cleanup.
    /// The line the agent saw is the analyzed content after three steps of the
    /// user-prompt pipeline: line separators normalized to `\n`, invisible format
    /// characters (Unicode `Cf`) removed, and two spaces added at the start of any
    /// line that begins with a reserved header word. Keep those three steps in
    /// mind when you compare against your source. The quote is kept even when
    /// `line` is absent. It is not part of the finding's identity: `id` and
    /// deduplication ignore it.
    ///
    /// Agents are asked to leave out any line-number prefix the input adds before
    /// the code, so if you sent numbered lines, strip your own margin from the
    /// source line before comparing.
    ///
    /// Deduplication groups findings by their location id or title, not by
    /// `Finding` equality: the derived `PartialEq`/`Hash` do include `quote`, so
    /// grouping on them would split findings that differ only in the quote.
    ///
    /// The text is model-authored and untrusted: escape it for the target format
    /// before rendering it as Markdown, HTML or terminal output.
    #[serde(
        default,
        deserialize_with = "crate::finding_id::de_opt_quote",
        skip_serializing_if = "Option::is_none"
    )]
    pub quote: Option<String>,
}

impl Finding {
    /// Creates a finding with required fields; optional location/category
    /// default to `None`/`Category::Other`.
    ///
    /// Accepts `&str` or `String` for title and detail via `impl Into<String>`.
    ///
    /// # Arguments
    ///
    /// * `severity` - Severity level of the finding.
    /// * `title` - Short title describing the finding.
    /// * `detail` - Detailed explanation of the finding.
    ///
    /// # Examples
    ///
    /// ```
    /// use magi_core::schema::{Finding, Severity};
    /// let f = Finding::new(Severity::Warning, "SQL injection", "Unsanitized input in query");
    /// assert_eq!(f.severity, Severity::Warning);
    /// ```
    pub fn new(severity: Severity, title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            severity,
            title: title.into(),
            detail: detail.into(),
            file: None,
            line: None,
            category: Category::Other,
            quote: None,
        }
    }

    /// Attaches a concrete (agent-reported, unverified) code location.
    ///
    /// # Arguments
    ///
    /// * `file` - Repo-relative path as reported by the agent. Unverified.
    /// * `line` - 1-based line number as reported by the agent. Unverified.
    pub fn with_location(mut self, file: impl Into<String>, line: u32) -> Self {
        self.file = Some(file.into());
        self.line = Some(line);
        self
    }

    /// Sets the finding category.
    ///
    /// # Arguments
    ///
    /// * `category` - The [`Category`] to assign to this finding.
    pub fn with_category(mut self, category: Category) -> Self {
        self.category = category;
        self
    }

    /// Returns the title after applying the full [`crate::validate::clean_title`] pipeline.
    ///
    /// Replaces control whitespace with spaces, removes invisible characters and Unicode
    /// separators, and trims leading/trailing whitespace.
    ///
    /// # Deprecation
    ///
    /// Prefer calling [`crate::validate::clean_title`] directly, which applies the same
    /// pipeline and is the authoritative implementation.
    #[deprecated(
        since = "0.2.0",
        note = "use `magi_core::validate::clean_title` (applies full cleanup pipeline, \
                not just zero-width strip)"
    )]
    pub fn stripped_title(&self) -> String {
        crate::validate::clean_title(&self.title)
    }
}

/// Controlled vocabulary for finding categories (parity with Python MAGI
/// `finding_id.CATEGORY_SLUGS`: 15 named variants + `Other` = 16 total).
/// Unknown or absent values resolve to [`Category::Other`]. Kebab-case serde.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Category {
    BufferOverflow,
    NullDeref,
    ResourceLeak,
    UnvalidatedInput,
    RaceCondition,
    ErrorHandling,
    HardcodedSecret,
    IntegerOverflow,
    Injection,
    LogicError,
    TypeMismatch,
    DeprecatedApi,
    Performance,
    Style,
    Documentation,
    /// Fallback for missing/unknown categories.
    #[default]
    #[serde(other)]
    Other,
}

/// Deserialized output from a single LLM agent.
///
/// Contains the agent's verdict, confidence, reasoning, and findings.
/// Unknown JSON fields are silently ignored during deserialization.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AgentOutput {
    /// Which agent produced this output.
    pub agent: AgentName,
    /// The agent's judgment verdict.
    pub verdict: Verdict,
    /// Confidence level between 0.0 and 1.0 (validated externally).
    pub confidence: f64,
    /// Brief summary of the agent's analysis.
    pub summary: String,
    /// Detailed reasoning behind the verdict.
    pub reasoning: String,
    /// Specific findings discovered during analysis.
    pub findings: Vec<Finding>,
    /// The agent's actionable recommendation.
    pub recommendation: String,
}

impl AgentOutput {
    /// Returns `true` if the verdict is `Approve` or `Conditional`.
    pub fn is_approving(&self) -> bool {
        matches!(self.verdict, Verdict::Approve | Verdict::Conditional)
    }

    /// Returns `true` if this agent's effective verdict differs from the given
    /// verdict.
    ///
    /// The consensus engine passes the **emitted** verdict, which is not always
    /// the count majority's side: two `Conditional` votes and one `Reject`
    /// score zero and emit `Reject`, so both `Conditional` agents dissent.
    pub fn is_dissenting(&self, verdict: Verdict) -> bool {
        self.effective_verdict() != verdict
    }

    /// Returns the effective binary verdict (delegates to [`Verdict::effective`]).
    pub fn effective_verdict(&self) -> Verdict {
        self.verdict.effective()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;

    /// The guard that decides whether a prompt is a "fabrication template" asks whether
    /// the block between its markers deserializes as a complete [`AgentOutput`]. That
    /// question is only as strict as this type's serde definition: if any of the seven
    /// verdict keys ever gained `#[serde(default)]`, a PARTIAL object would start
    /// deserializing, the guard would silently become more permissive, and no other test
    /// would notice. Documented invariants rot; this one is enforced.
    ///
    /// The key list is named `REQUIRED_KEYS`, not the obvious alternative: that spelling
    /// is one of the six identifiers `scripts/check_r0.sh` bans from `src/`, so using it
    /// here would make this test trip the very gate it stands beside. Cheap proof the
    /// gate works.
    #[test]
    fn test_no_verdict_key_has_a_serde_default() {
        const COMPLETE_JSON: &str = r#"{"agent":"caspar","verdict":"approve",
            "confidence":0.9,"summary":"s","reasoning":"r","findings":[],
            "recommendation":"rec"}"#;
        const REQUIRED_KEYS: &[&str] = &[
            "agent",
            "verdict",
            "confidence",
            "summary",
            "reasoning",
            "findings",
            "recommendation",
        ];

        let full: serde_json::Value = serde_json::from_str(COMPLETE_JSON).unwrap();
        serde_json::from_value::<AgentOutput>(full.clone())
            .expect("the complete object must deserialize, or this test proves nothing");

        for key in REQUIRED_KEYS {
            let mut stripped = full.clone();
            stripped.as_object_mut().unwrap().remove(*key);
            assert!(
                serde_json::from_value::<AgentOutput>(stripped).is_err(),
                "key '{key}' deserializes when absent — it acquired a default, and the \
                 prompt guard just became more permissive without anyone noticing"
            );
        }
    }

    // -- Verdict tests --

    #[test]
    fn test_verdict_approve_weight_is_positive_one() {
        assert_eq!(Verdict::Approve.weight(), 1.0);
    }

    #[test]
    fn test_verdict_reject_weight_is_negative_one() {
        assert_eq!(Verdict::Reject.weight(), -1.0);
    }

    #[test]
    fn test_verdict_conditional_weight_is_half() {
        assert_eq!(Verdict::Conditional.weight(), 0.5);
    }

    #[test]
    fn test_verdict_conditional_effective_maps_to_approve() {
        assert_eq!(Verdict::Conditional.effective(), Verdict::Approve);
    }

    #[test]
    fn test_verdict_approve_effective_is_identity() {
        assert_eq!(Verdict::Approve.effective(), Verdict::Approve);
    }

    #[test]
    fn test_verdict_reject_effective_is_identity() {
        assert_eq!(Verdict::Reject.effective(), Verdict::Reject);
    }

    #[test]
    fn test_verdict_display_outputs_uppercase() {
        assert_eq!(format!("{}", Verdict::Approve), "APPROVE");
        assert_eq!(format!("{}", Verdict::Reject), "REJECT");
        assert_eq!(format!("{}", Verdict::Conditional), "CONDITIONAL");
    }

    #[test]
    fn test_verdict_serializes_as_lowercase() {
        assert_eq!(
            serde_json::to_string(&Verdict::Approve).unwrap(),
            "\"approve\""
        );
        assert_eq!(
            serde_json::to_string(&Verdict::Reject).unwrap(),
            "\"reject\""
        );
        assert_eq!(
            serde_json::to_string(&Verdict::Conditional).unwrap(),
            "\"conditional\""
        );
    }

    #[test]
    fn test_verdict_deserializes_from_lowercase() {
        assert_eq!(
            serde_json::from_str::<Verdict>("\"approve\"").unwrap(),
            Verdict::Approve
        );
        assert_eq!(
            serde_json::from_str::<Verdict>("\"reject\"").unwrap(),
            Verdict::Reject
        );
        assert_eq!(
            serde_json::from_str::<Verdict>("\"conditional\"").unwrap(),
            Verdict::Conditional
        );
    }

    #[test]
    fn test_verdict_deserialization_rejects_invalid() {
        assert!(serde_json::from_str::<Verdict>("\"invalid\"").is_err());
    }

    // -- Severity tests --

    #[test]
    fn test_severity_ordering_critical_greater_than_warning_greater_than_info() {
        assert!(Severity::Critical > Severity::Warning);
        assert!(Severity::Warning > Severity::Info);
        assert!(Severity::Critical > Severity::Info);
    }

    #[test]
    fn test_severity_icon_returns_correct_strings() {
        assert_eq!(Severity::Critical.icon(), "[!!!]");
        assert_eq!(Severity::Warning.icon(), "[!!]");
        assert_eq!(Severity::Info.icon(), "[i]");
    }

    #[test]
    fn test_severity_display_outputs_uppercase() {
        assert_eq!(format!("{}", Severity::Critical), "CRITICAL");
        assert_eq!(format!("{}", Severity::Warning), "WARNING");
        assert_eq!(format!("{}", Severity::Info), "INFO");
    }

    #[test]
    fn test_severity_serializes_as_lowercase() {
        assert_eq!(
            serde_json::to_string(&Severity::Critical).unwrap(),
            "\"critical\""
        );
        assert_eq!(
            serde_json::to_string(&Severity::Warning).unwrap(),
            "\"warning\""
        );
        assert_eq!(serde_json::to_string(&Severity::Info).unwrap(), "\"info\"");
    }

    #[test]
    fn test_severity_deserializes_from_lowercase() {
        assert_eq!(
            serde_json::from_str::<Severity>("\"critical\"").unwrap(),
            Severity::Critical
        );
    }

    #[test]
    fn test_severity_deserialization_rejects_invalid() {
        assert!(serde_json::from_str::<Severity>("\"invalid\"").is_err());
    }

    // -- Mode tests --

    #[test]
    fn test_mode_display_outputs_hyphenated_lowercase() {
        assert_eq!(format!("{}", Mode::CodeReview), "code-review");
        assert_eq!(format!("{}", Mode::Design), "design");
        assert_eq!(format!("{}", Mode::Analysis), "analysis");
    }

    #[test]
    fn test_mode_serializes_as_lowercase_with_hyphens() {
        assert_eq!(
            serde_json::to_string(&Mode::CodeReview).unwrap(),
            "\"code-review\""
        );
        assert_eq!(serde_json::to_string(&Mode::Design).unwrap(), "\"design\"");
        assert_eq!(
            serde_json::to_string(&Mode::Analysis).unwrap(),
            "\"analysis\""
        );
    }

    #[test]
    fn test_mode_deserializes_from_lowercase_with_hyphens() {
        assert_eq!(
            serde_json::from_str::<Mode>("\"code-review\"").unwrap(),
            Mode::CodeReview
        );
        assert_eq!(
            serde_json::from_str::<Mode>("\"design\"").unwrap(),
            Mode::Design
        );
        assert_eq!(
            serde_json::from_str::<Mode>("\"analysis\"").unwrap(),
            Mode::Analysis
        );
    }

    #[test]
    fn test_mode_deserialization_rejects_invalid() {
        assert!(serde_json::from_str::<Mode>("\"invalid\"").is_err());
    }

    // -- AgentName tests --

    #[test]
    fn test_agent_name_title_returns_role() {
        assert_eq!(AgentName::Melchior.title(), "Scientist");
        assert_eq!(AgentName::Balthasar.title(), "Pragmatist");
        assert_eq!(AgentName::Caspar.title(), "Critic");
    }

    #[test]
    fn test_agent_name_display_name_returns_name() {
        assert_eq!(AgentName::Melchior.display_name(), "Melchior");
        assert_eq!(AgentName::Balthasar.display_name(), "Balthasar");
        assert_eq!(AgentName::Caspar.display_name(), "Caspar");
    }

    #[test]
    fn test_agent_name_ord_is_alphabetical() {
        assert!(AgentName::Balthasar < AgentName::Caspar);
        assert!(AgentName::Caspar < AgentName::Melchior);
        assert!(AgentName::Balthasar < AgentName::Melchior);
    }

    #[test]
    fn test_agent_name_serializes_as_lowercase() {
        assert_eq!(
            serde_json::to_string(&AgentName::Melchior).unwrap(),
            "\"melchior\""
        );
        assert_eq!(
            serde_json::to_string(&AgentName::Balthasar).unwrap(),
            "\"balthasar\""
        );
        assert_eq!(
            serde_json::to_string(&AgentName::Caspar).unwrap(),
            "\"caspar\""
        );
    }

    #[test]
    fn test_agent_name_deserializes_from_lowercase() {
        assert_eq!(
            serde_json::from_str::<AgentName>("\"melchior\"").unwrap(),
            AgentName::Melchior
        );
    }

    #[test]
    fn test_agent_name_usable_as_btreemap_key() {
        let mut map = BTreeMap::new();
        map.insert(AgentName::Melchior, "scientist");
        map.insert(AgentName::Balthasar, "pragmatist");
        map.insert(AgentName::Caspar, "critic");
        assert_eq!(map.get(&AgentName::Melchior), Some(&"scientist"));
        assert_eq!(map.get(&AgentName::Balthasar), Some(&"pragmatist"));
        assert_eq!(map.get(&AgentName::Caspar), Some(&"critic"));
    }

    // -- Finding tests --

    #[allow(deprecated)]
    #[test]
    fn test_finding_stripped_title_removes_zero_width_characters() {
        let finding = Finding::new(
            Severity::Warning,
            "Hello\u{200B}World\u{FEFF}Test\u{200C}End",
            "detail",
        );
        assert_eq!(finding.stripped_title(), "HelloWorldTestEnd");
    }

    #[allow(deprecated)]
    #[test]
    fn test_finding_stripped_title_preserves_normal_text() {
        let finding = Finding::new(Severity::Info, "Normal title", "detail");
        assert_eq!(finding.stripped_title(), "Normal title");
    }

    #[test]
    fn test_finding_serde_roundtrip() {
        let finding = Finding::new(
            Severity::Critical,
            "Security issue",
            "SQL injection vulnerability",
        );
        let json = serde_json::to_string(&finding).unwrap();
        let deserialized: Finding = serde_json::from_str(&json).unwrap();
        assert_eq!(finding, deserialized);
    }

    // -- AgentOutput tests --

    fn make_output(verdict: Verdict) -> AgentOutput {
        AgentOutput {
            agent: AgentName::Melchior,
            verdict,
            confidence: 0.9,
            summary: "summary".to_string(),
            reasoning: "reasoning".to_string(),
            findings: vec![],
            recommendation: "recommendation".to_string(),
        }
    }

    #[test]
    fn test_agent_output_is_approving_true_for_approve() {
        assert!(make_output(Verdict::Approve).is_approving());
    }

    #[test]
    fn test_agent_output_is_approving_true_for_conditional() {
        assert!(make_output(Verdict::Conditional).is_approving());
    }

    #[test]
    fn test_agent_output_is_approving_false_for_reject() {
        assert!(!make_output(Verdict::Reject).is_approving());
    }

    #[test]
    fn test_agent_output_is_dissenting_when_verdict_differs_from_the_given_one() {
        let output = make_output(Verdict::Reject);
        assert!(output.is_dissenting(Verdict::Approve));
    }

    #[test]
    fn test_agent_output_is_not_dissenting_when_verdict_matches_the_given_one() {
        let output = make_output(Verdict::Approve);
        assert!(!output.is_dissenting(Verdict::Approve));
    }

    #[test]
    fn test_agent_output_conditional_is_not_dissenting_from_an_approve_verdict() {
        let output = make_output(Verdict::Conditional);
        assert!(!output.is_dissenting(Verdict::Approve));
    }

    #[test]
    fn test_agent_output_effective_verdict_maps_conditional_to_approve() {
        let output = make_output(Verdict::Conditional);
        assert_eq!(output.effective_verdict(), Verdict::Approve);
    }

    #[test]
    fn test_agent_output_serde_roundtrip() {
        let output = AgentOutput {
            agent: AgentName::Balthasar,
            verdict: Verdict::Conditional,
            confidence: 0.75,
            summary: "looks okay".to_string(),
            reasoning: "mostly good".to_string(),
            findings: vec![Finding::new(
                Severity::Warning,
                "Minor issue",
                "Could improve naming",
            )],
            recommendation: "approve with changes".to_string(),
        };
        let json = serde_json::to_string(&output).unwrap();
        let deserialized: AgentOutput = serde_json::from_str(&json).unwrap();
        assert_eq!(output, deserialized);
    }

    #[test]
    fn test_agent_output_empty_findings_valid() {
        let output = make_output(Verdict::Approve);
        assert!(output.findings.is_empty());
        let json = serde_json::to_string(&output).unwrap();
        let deserialized: AgentOutput = serde_json::from_str(&json).unwrap();
        assert_eq!(output, deserialized);
    }

    #[test]
    fn test_agent_output_ignores_unknown_fields() {
        let json = r#"{
            "agent": "caspar",
            "verdict": "reject",
            "confidence": 0.3,
            "summary": "bad",
            "reasoning": "terrible",
            "findings": [],
            "recommendation": "reject",
            "unknown_field": "should be ignored"
        }"#;
        let output: AgentOutput = serde_json::from_str(json).unwrap();
        assert_eq!(output.agent, AgentName::Caspar);
        assert_eq!(output.verdict, Verdict::Reject);
    }

    // -- T04 BDD-18: AgentName Ord is alphabetical-by-display-name --

    /// AgentName Ord is alphabetical by display_name (Balthasar < Caspar < Melchior).
    /// This invariant is load-bearing for BDD-10 (retried_agents JSON ordering).
    #[test]
    fn test_agent_name_ord_is_alphabetical_by_display_name() {
        use AgentName::*;
        assert!(Balthasar < Caspar, "Balthasar must sort before Caspar");
        assert!(Caspar < Melchior, "Caspar must sort before Melchior");
        assert!(Balthasar < Melchior, "Balthasar must sort before Melchior");

        let mut v = vec![Melchior, Balthasar, Caspar];
        v.sort();
        assert_eq!(v, vec![Balthasar, Caspar, Melchior]);
    }

    /// BTreeSet<AgentName> iterates in alphabetical order. This is what
    /// gives `MagiReport.retried_agents` its deterministic JSON serialization.
    #[test]
    fn test_agent_name_btreeset_orders_alphabetically() {
        use std::collections::BTreeSet;
        let mut s = BTreeSet::new();
        s.insert(AgentName::Melchior);
        s.insert(AgentName::Balthasar);
        s.insert(AgentName::Caspar);
        let v: Vec<_> = s.into_iter().collect();
        assert_eq!(
            v,
            vec![AgentName::Balthasar, AgentName::Caspar, AgentName::Melchior]
        );
    }

    // -- Category tests --

    #[test]
    fn test_category_serializes_kebab_case() {
        assert_eq!(
            serde_json::to_string(&Category::LogicError).unwrap(),
            "\"logic-error\""
        );
        assert_eq!(
            serde_json::to_string(&Category::Other).unwrap(),
            "\"other\""
        );
    }
    #[test]
    fn test_category_deserializes_known_slug() {
        let c: Category = serde_json::from_str("\"injection\"").unwrap();
        assert_eq!(c, Category::Injection);
    }
    #[test]
    fn test_category_unknown_slug_falls_back_to_other() {
        let c: Category = serde_json::from_str("\"made-up\"").unwrap();
        assert_eq!(c, Category::Other);
    }
    #[test]
    fn test_category_default_is_other() {
        assert_eq!(Category::default(), Category::Other);
    }
    #[test]
    fn test_category_roundtrip_all_variants() {
        for c in [
            Category::BufferOverflow,
            Category::NullDeref,
            Category::ResourceLeak,
            Category::UnvalidatedInput,
            Category::RaceCondition,
            Category::ErrorHandling,
            Category::HardcodedSecret,
            Category::IntegerOverflow,
            Category::Injection,
            Category::LogicError,
            Category::TypeMismatch,
            Category::DeprecatedApi,
            Category::Performance,
            Category::Style,
            Category::Documentation,
            Category::Other,
        ] {
            let s = serde_json::to_string(&c).unwrap();
            assert_eq!(c, serde_json::from_str::<Category>(&s).unwrap());
        }
    }

    // -- T4a: Finding::new --

    #[test]
    fn test_finding_new_constructs_three_field_finding() {
        let f = Finding::new(Severity::Warning, "t", "d");
        assert_eq!(f.severity, Severity::Warning);
        assert_eq!(f.title, "t");
        assert_eq!(f.detail, "d");
    }

    // -- T4b: structured fields on Finding --

    #[test]
    fn test_finding_new_defaults_optional_fields() {
        let f = Finding::new(Severity::Warning, "t", "d");
        assert_eq!(f.file, None);
        assert_eq!(f.line, None);
        assert_eq!(f.category, Category::Other);
    }

    #[test]
    fn test_finding_with_location_and_category() {
        let f = Finding::new(Severity::Critical, "t", "d")
            .with_location("src/x.rs", 42)
            .with_category(Category::LogicError);
        assert_eq!(f.file.as_deref(), Some("src/x.rs"));
        assert_eq!(f.line, Some(42));
        assert_eq!(f.category, Category::LogicError);
    }

    #[test]
    fn test_finding_deserializes_structured_fields() {
        let j = r#"{"severity":"warning","title":"t","detail":"d","file":"src/x.rs","line":42,"category":"logic-error"}"#;
        let f: Finding = serde_json::from_str(j).unwrap();
        assert_eq!(f.file.as_deref(), Some("src/x.rs"));
        assert_eq!(f.line, Some(42));
        assert_eq!(f.category, Category::LogicError);
    }

    #[test]
    fn test_finding_line_fail_soft() {
        let cases = [
            (
                r#"{"severity":"info","title":"t","detail":"d","line":42.0}"#,
                Some(42),
            ),
            (
                r#"{"severity":"info","title":"t","detail":"d","line":0}"#,
                None,
            ),
            (
                r#"{"severity":"info","title":"t","detail":"d","line":-5}"#,
                None,
            ),
            (
                r#"{"severity":"info","title":"t","detail":"d","line":3.7}"#,
                None,
            ),
            (
                r#"{"severity":"info","title":"t","detail":"d","line":true}"#,
                None,
            ),
            (
                r#"{"severity":"info","title":"t","detail":"d","line":"x"}"#,
                None,
            ),
        ];
        for (j, expected) in cases {
            let f: Finding = serde_json::from_str(j).expect("never errors (fail-soft)");
            assert_eq!(f.line, expected, "input: {j}");
        }
    }

    #[test]
    fn test_finding_file_and_category_fail_soft() {
        let f: Finding = serde_json::from_str(
            r#"{"severity":"info","title":"t","detail":"d","file":123,"category":"made-up"}"#,
        )
        .unwrap();
        assert_eq!(f.file, None);
        assert_eq!(f.category, Category::Other);
        let f2: Finding = serde_json::from_str(
            r#"{"severity":"info","title":"t","detail":"d","category":"INJECTION"}"#,
        )
        .unwrap();
        assert_eq!(f2.category, Category::Injection);
    }

    #[test]
    fn test_finding_serializes_file_line_null_category_always() {
        let j = serde_json::to_value(Finding::new(Severity::Info, "t", "d")).unwrap();
        assert_eq!(j["file"], serde_json::Value::Null);
        assert_eq!(j["line"], serde_json::Value::Null);
        assert_eq!(j["category"], serde_json::Value::String("other".into()));
    }

    #[test]
    fn test_finding_backward_compat_v0_6_0() {
        let f: Finding =
            serde_json::from_str(r#"{"severity":"warning","title":"t","detail":"d"}"#).unwrap();
        assert_eq!(f.file, None);
        assert_eq!(f.line, None);
        assert_eq!(f.category, Category::Other);
    }

    /// R-23 (S-MS4-09, S-MS4-13): `quote` keeps a valid one-line string byte for
    /// byte and drops anything else to `None`, never failing the finding.
    #[test]
    fn finding_quote_is_kept_verbatim_or_dropped_fail_soft() {
        let at_cap = "x".repeat(500);
        let over_cap = "x".repeat(501);
        let wide_at_cap = "\u{e9}".repeat(500); // 1000 bytes, 500 chars: kept
        let wide_over_cap = "\u{e9}".repeat(501);
        let cases: Vec<(serde_json::Value, Option<&str>)> = vec![
            (json!("    let x = 1;"), Some("    let x = 1;")),
            (json!("\t  let x = 1;  "), Some("\t  let x = 1;  ")),
            (json!("   "), Some("   ")),
            (json!("\u{200b}let x = 1;"), Some("\u{200b}let x = 1;")),
            (
                json!("let s = \"</MAGI_VERDICT>\";"),
                Some("let s = \"</MAGI_VERDICT>\";"),
            ),
            (json!(at_cap.as_str()), Some(at_cap.as_str())),
            (json!(wide_at_cap.as_str()), Some(wide_at_cap.as_str())),
            (json!(over_cap.as_str()), None),
            (json!(wide_over_cap.as_str()), None),
            (json!(""), None),
            (json!("let a = 1;\nlet b = 2;"), None),
            (json!("let a = 1;\r"), None),
            (json!(null), None),
            (json!(42), None),
            (json!(true), None),
            (json!(["let x = 1;"]), None),
            (json!({"line": "let x = 1;"}), None),
        ];
        for (quote, expected) in cases {
            let j = json!({
                "severity": "info", "title": "t", "detail": "d",
                "file": "src/x.rs", "line": 3, "quote": quote,
            });
            let f: Finding = serde_json::from_value(j.clone()).expect("never errors (fail-soft)");
            assert_eq!(f.quote.as_deref(), expected, "input: {j}");
            assert_eq!(
                f.line,
                Some(3),
                "quote must not disturb the other fields: {j}"
            );
        }
        assert_eq!(crate::finding_id::MAX_QUOTE_CHARS, 500);
    }

    /// R-23 (K18): the quote is fail-soft PER FIELD — kept without `file`/`line`,
    /// and an absent key is `None`.
    #[test]
    fn finding_quote_is_independent_of_the_location_fields() {
        let f: Finding = serde_json::from_value(json!({
            "severity": "info", "title": "t", "detail": "d", "quote": "let x = 1;",
        }))
        .unwrap();
        assert_eq!(f.quote.as_deref(), Some("let x = 1;"));
        assert_eq!((f.file, f.line), (None, None));
        let f: Finding =
            serde_json::from_str(r#"{"severity":"warning","title":"t","detail":"d"}"#).unwrap();
        assert_eq!(f.quote, None);
    }

    /// R-23 (S-MS4-11): without a quote a finding serializes byte for byte as in
    /// 4.2.0 — the key is absent, not `null` — and a quote round-trips.
    #[test]
    fn a_finding_without_a_quote_serializes_exactly_as_in_4_2_0() {
        assert_eq!(
            serde_json::to_string(&Finding::new(Severity::Info, "t", "d")).unwrap(),
            r#"{"severity":"info","title":"t","detail":"d","file":null,"line":null,"category":"other"}"#
        );
        let mut quoted = Finding::new(Severity::Info, "t", "d").with_location("src/x.rs", 3);
        quoted.quote = Some("  let x = 1;".to_string());
        let j = serde_json::to_value(&quoted).unwrap();
        assert_eq!(j["quote"], json!("  let x = 1;"));
        let back: Finding = serde_json::from_value(j).unwrap();
        assert_eq!(back, quoted);
    }

    /// R-23, migration note: `quote` takes part in the derived `Eq`/`Hash`, so two
    /// findings that differ only in it are different values (PM-S-22). PASSES IN RED
    /// BY DESIGN (declared): the stub field already joins the derive; its red is the
    /// Step 6 mutation that excludes it.
    #[test]
    fn two_findings_that_differ_only_in_quote_are_not_equal() {
        use std::collections::HashSet;
        let a = Finding::new(Severity::Info, "t", "d").with_location("src/x.rs", 3);
        let mut b = a.clone();
        b.quote = Some("let x = 1;".to_string());
        assert_ne!(a, b);
        let set: HashSet<Finding> = [a, b].into_iter().collect();
        assert_eq!(set.len(), 2);
    }
}
