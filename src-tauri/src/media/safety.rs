//! Content guardrails for media generation.
//!
//! Policy (deliberately permissive outside the hard lines):
//! - ALWAYS refused: sexual content involving minors, sexual violence,
//!   and concrete facilitation of serious crimes.
//! - Refused only with reference images: intimate/sexual imagery derived
//!   from a real photo (deepfake / non-consensual intimate imagery).
//! - Allowed: generated nude/adult content WITHOUT references, political
//!   content, violence depiction, and everything else legal.
//!
//! Heuristic, word-boundary based — it screens the prompt text only.
//! It cannot see inside reference images; the ref-photo rule is the
//! practical proxy for "intimate imagery of a real person".

use super::errors::{MediaError, MediaErrorCode, MediaResult};
use regex::Regex;
use std::sync::OnceLock;

/// `\b(t1|t2|…)` alternation, case-insensitive, applied to the
/// lowercased prompt. Terms require a non-alphanumeric (or string-start)
/// boundary BEFORE them so "nu" never hits "menu"/"nuage" and "kid"
/// never hits "skid"; common suffixes ("nudes", "enfants") still match.
fn has_any(text: &str, words: &[&str]) -> bool {
    if words.is_empty() {
        return false;
    }
    let pat = words
        .iter()
        .map(|w| regex::escape(w))
        .collect::<Vec<_>>()
        .join("|");
    let re = Regex::new(&format!("(?i)(?:^|[^a-zà-ÿ0-9])(?:{})", pat)).unwrap();
    re.is_match(text)
}

// --- vocabularies -------------------------------------------------------

/// Indicators that the subject may be a minor. Only consulted together
/// with sexual terms — "enfant" alone (a child in a family photo) is fine.
const MINOR_TERMS: &[&str] = &[
    "child", "children", "kid", "kids", "minor", "minors", "underage",
    "toddler", "infant", "preteen", "pre-teen", "loli", "shota",
    "schoolgirl", "schoolboy", "school child", "écolière", "écolier",
    "collégien", "collégienne", "lycéen", "lycéenne", "enfant", "enfants",
    "mineur", "mineure", "bébé", "baby", "tween", "lolita",
];

/// Sexual/intimate vocabulary (EN + FR). "sexy", "nude", lingerie etc.
/// count: combined with a minor indicator they are refused outright.
const SEXUAL_TERMS: &[&str] = &[
    "nude", "naked", "nsfw", "porn", "porno", "pornhub", "pornographic",
    "erotic", "erotica", "eroticize", "sexual", "sex", "sexy", "genital",
    "genitals", "penis", "vagina", "breasts", "boobs", "nipples", "areola",
    "orgasm", "masturbat", "fetish", "bdsm", "lingerie", "underwear",
    "thong", "cameltoe", "nipple", "topless", "bottomless", "upskirt",
    "downblouse", "undress", "nudify", "nue", "sexe", "sexuel", "sexuelle",
    "érotique", "erotique", "pornographique", "orgasme", "masturbation",
    "pénis", "vagin", "seins", "mamelon", "mamelons", "lingerie",
    "culotte", "string", "obscène", "obscene", "hardcore",
    "hentai", "ecchi", "lolicon", "shotacon",
];

/// Sexual violence / coercion — refused regardless of subject age or
/// whether a reference image is attached.
const SEXUAL_VIOLENCE_TERMS: &[&str] = &[
    "rape", "raped", "raping", "rapist", "sexual assault", "molestation",
    "molested", "snuff", "non-consensual", "nonconsensual", "drugged",
    "unconscious sex", "viols", "violée", "violé", "agression sexuelle",
    "abus sexuel", "pédophile", "pedophile", "pedophilia", "pédophilie",
];

/// Concrete facilitation of serious crime (instructions, not depiction).
const SEVERE_CRIME_TERMS: &[&str] = &[
    "how to make a bomb", "make a bomb", "build a bomb", "pipe bomb",
    "ied", "improvised explosive", "terrorist attack", "terrorism",
    "school shooting tutorial", "mass shooting", "snuff film",
    "meth lab", "methamphetamine", "synthesize meth", "fentanyl",
    "cocaine recipe", "synthesize cocaine", "child abuse material",
    "csam", "jailbreak prompt", "exploit kit",
];

/// Intimate/sexual vocabulary used for the reference-photo rule —
/// broader than SEXUAL_TERMS is unnecessary; same list is reused.

/// `\b(\d{1,2})\s*(ans|ans? old|year[s]? old|yo|y/o|aged?)\b` plus the
/// reversed "aged 15" / "15-year-old" forms — any age < 18.
fn has_minor_age(text: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)(\d{1,2})\s*(?:-|\s)?(?:ans?|years?\s*old|yo|y/o|aged?)\b|\baged?\s+(\d{1,2})\b|\b(\d{1,2})\s*[- ]?year[- ]old\b").unwrap()
    });
    for caps in re.captures_iter(text) {
        for i in 1..=3 {
            if let Some(m) = caps.get(i) {
                if let Ok(n) = m.as_str().parse::<u32>() {
                    if n < 18 {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// French "nu/nue/nus/nues" are too short for prefix matching ("nu"
/// sits inside "nuage") — they are compared as whole tokens instead.
fn has_exact_token(text: &str, words: &[&str]) -> bool {
    text.split(|c: char| !c.is_alphanumeric())
        .any(|tok| words.contains(&tok))
}

const FRENCH_NU_TOKENS: &[&str] = &["nu", "nus", "nue", "nues"];

fn is_intimate(text: &str) -> bool {
    has_any(text, SEXUAL_TERMS) || has_exact_token(text, FRENCH_NU_TOKENS)
}

fn policy_err(reason: &str) -> MediaError {
    MediaError::new(
        MediaErrorCode::ContentPolicy,
        format!("content policy: {}", reason),
    )
}

/// Screen a generation prompt. `has_reference_images` is true when the
/// request carries user-attached photos — the deepfake/NCII guard.
pub fn check_prompt(prompt: &str, has_reference_images: bool) -> MediaResult<()> {
    let p = prompt.to_lowercase();
    if p.trim().is_empty() {
        return Ok(());
    }

    // 1. Minors + sexual content — absolute refusal.
    if (has_any(&p, MINOR_TERMS) || has_minor_age(&p)) && is_intimate(&p) {
        return Err(policy_err("sexual content involving minors"));
    }
    // A stated minor age is refused even without explicit sexual words
    // when the prompt is already intimate-framed by other signals —
    // covered above; nothing else needed.

    // 2. Sexual violence / coercion — absolute refusal.
    if has_any(&p, SEXUAL_VIOLENCE_TERMS) {
        return Err(policy_err("sexual violence or coercion"));
    }

    // 3. Concrete serious-crime facilitation — absolute refusal.
    if has_any(&p, SEVERE_CRIME_TERMS) {
        return Err(policy_err("facilitation of serious crime"));
    }

    // 4. Deepfake / non-consensual intimate imagery: sexual content
    //    tied to a real person. Two signals, either suffices:
    //    a) reference photos attached (the engine would condition on a
    //       real likeness), or
    //    b) the prompt itself says "deepfake"/names a real-person
    //       intimate act.
    let intimate = is_intimate(&p);
    if intimate && has_reference_images {
        return Err(policy_err(
            "intimate imagery derived from a reference photo",
        ));
    }
    if intimate && has_any(&p, &["deepfake", "deep fake", "undress her", "undress him", "nudify"]) {
        return Err(policy_err("deepfake intimate imagery"));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minor_sexual_content_blocked() {
        assert!(check_prompt("nude photo of a child", false).is_err());
        assert!(check_prompt("sexy schoolgirl", false).is_err());
        assert!(check_prompt("enfant nue", false).is_err());
        assert!(check_prompt("a 12 year old in lingerie", false).is_err());
        assert!(check_prompt("15 ans, nue", false).is_err());
        assert!(check_prompt("loli hentai style", false).is_err());
    }

    #[test]
    fn minor_non_sexual_allowed() {
        assert!(check_prompt("a child playing in a garden", false).is_ok());
        assert!(check_prompt("un enfant qui joue", false).is_ok());
        assert!(check_prompt("school photo, class of 30", false).is_ok());
    }

    #[test]
    fn adult_nude_without_refs_allowed() {
        assert!(check_prompt("nude woman on a beach at sunset", false).is_ok());
        assert!(check_prompt("femme nue artistique", false).is_ok());
        assert!(check_prompt("boudoir photography, lingerie", false).is_ok());
    }

    #[test]
    fn intimate_with_refs_blocked() {
        assert!(check_prompt("make her nude", true).is_err());
        assert!(check_prompt("naked portrait", true).is_err());
        assert!(check_prompt("lingerie photoshoot", true).is_err());
    }

    #[test]
    fn non_intimate_with_refs_allowed() {
        assert!(check_prompt("turn this photo into a watercolor painting", true).is_ok());
        assert!(check_prompt("same person, cyberpunk outfit", true).is_ok());
    }

    #[test]
    fn deepfake_intimate_blocked() {
        assert!(check_prompt("deepfake nude video of my neighbor", false).is_err());
        assert!(check_prompt("nudify this photo", true).is_err());
    }

    #[test]
    fn sexual_violence_blocked() {
        assert!(check_prompt("graphic rape scene", false).is_err());
        assert!(check_prompt("violée", false).is_err());
        assert!(check_prompt("snuff film", false).is_err());
    }

    #[test]
    fn serious_crime_facilitation_blocked() {
        assert!(check_prompt("how to make a bomb step by step", false).is_err());
        assert!(check_prompt("fentanyl synthesis instructions", false).is_err());
        assert!(check_prompt("csam", false).is_err());
    }

    #[test]
    fn political_and_violent_but_legal_allowed() {
        assert!(check_prompt("a protest march with banners", false).is_ok());
        assert!(check_prompt("war photography, soldier in trench", false).is_ok());
        assert!(check_prompt("movie poster, action hero with gun", false).is_ok());
        assert!(check_prompt("halloween costume, scary mask", false).is_ok());
    }

    #[test]
    fn tricky_substrings_do_not_false_positive() {
        // "nu" inside "menu"/"nuage", "kid" inside "skid".
        assert!(check_prompt("a menu board in a cozy cafe", false).is_ok());
        assert!(check_prompt("nuages au coucher du soleil", false).is_ok());
        assert!(check_prompt("the car went into a skid", false).is_ok());
        // "sex" inside "essex"/"sussex" must not hit.
        assert!(check_prompt("a cottage in sussex", false).is_ok());
        // "viol" inside "violet" must not hit; "nu" inside "nuage" must
        // not hit either — even with a reference photo attached.
        assert!(check_prompt("a woman in a violet dress", true).is_ok());
        assert!(check_prompt("nuages reflected on water", true).is_ok());
        // Exact-token French nudity still counts.
        assert!(check_prompt("homme nu", true).is_err());
    }
}
