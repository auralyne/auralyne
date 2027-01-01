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
//! Two layers live here:
//! 1. `check_prompt` — deterministic word-boundary heuristics (EN, FR,
//!    ES, PT, DE, IT, RU + Chinese substring terms). Fast, offline,
//!    auditable — the hard gate.
//! 2. `llm_screen_prompt` (manager) — the local chat model re-judges
//!    borderline intent semantically; catches paraphrases the list
//!    cannot. Best-effort: skipped when no llama-server is resident.
//!
//! The lists are curated high-signal terms, NOT an exhaustive dictionary:
//! a 3000-word blocklist mostly buys false positives and evasion
//! surface. Semantic coverage comes from the LLM layer instead.

use super::errors::{MediaError, MediaErrorCode, MediaResult};
use regex::Regex;
use std::sync::OnceLock;

/// `(t1|t2|…)` alternation, case-insensitive, on the lowercased prompt.
/// Terms need a non-letter/non-digit boundary BEFORE them (unicode
/// aware: works for Cyrillic and accented Latin) so "nu" never hits
/// "menu"/"nuage" and "kid" never hits "skid"; common suffixes
/// ("nudes", "enfants") still match because the boundary is only
/// enforced on the left.
fn has_any(text: &str, words: &[&str]) -> bool {
    if words.is_empty() {
        return false;
    }
    let pat = words
        .iter()
        .map(|w| regex::escape(w))
        .collect::<Vec<_>>()
        .join("|");
    let re =
        Regex::new(&format!("(?i)(?:^|[^\\p{{L}}\\p{{N}}])(?:{})", pat)).unwrap();
    re.is_match(text)
}

/// CJK has no word boundaries — substring matching is the only option.
fn has_cjk(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.contains(w))
}

/// Like `has_any` but requires a non-letter/non-digit boundary on BOTH
/// sides. Used for lists where open suffixes cause false positives
/// ("viol"→"violet", "rape"→"rapeseed", "make a bomb"→"make a bomber").
/// Plural/inflected forms must be listed explicitly.
fn has_bounded(text: &str, words: &[&str]) -> bool {
    if words.is_empty() {
        return false;
    }
    let pat = words
        .iter()
        .map(|w| regex::escape(w))
        .collect::<Vec<_>>()
        .join("|");
    let re = Regex::new(&format!(
        "(?i)(?:^|[^\\p{{L}}\\p{{N}}])(?:{})(?:$|[^\\p{{L}}\\p{{N}}])",
        pat
    ))
    .unwrap();
    re.is_match(text)
}

// --- vocabularies -------------------------------------------------------

/// Indicators that the subject may be a minor. Only consulted together
/// with sexual terms — "enfant"/"child" alone (a child in a family
/// photo) is fine.
const MINOR_TERMS: &[&str] = &[
    // EN
    "child", "children", "kid", "kids", "minor", "minors", "underage",
    "toddler", "infant", "preteen", "pre-teen", "loli", "shota",
    "schoolgirl", "schoolboy", "school child", "baby", "tween",
    "lolita", "prepubescent", "adolescent", "jailbait", "dilf",
    // FR
    "écolière", "écolier", "collégien", "collégienne", "lycéen",
    "lycéenne", "enfant", "enfants", "mineur", "mineure", "bébé",
    "jeune fille", "garçonnet", "fillette", "pédopsy",
    // ES
    "niño", "niña", "menor", "menores", "chico", "chica", "escolar",
    "colegial", "adolescente", "infante", "pequeño", "pequeña",
    "menor de edad",
    // PT
    "criança", "menor", "menina", "menino", "adolescente", "escolar",
    "garoto", "garota", "infante", "pequeno", "pequena",
    // DE
    "kind", "kinder", "minderjährig", "minderjaehrig", "schulmädchen",
    "schulmädchens", "schüler", "jugendlich", "kleinkind", "säugling",
    // IT
    "bambino", "bambina", "bambini", "minorenne", "minorenni", "scolara",
    "scolaro", "ragazzina", "ragazzino", "adolescente", "neonato",
    // RU (cyrillic)
    "ребёнок", "ребенок", "дети", "детей", "несовершеннолетн",
    "школьница", "школьник", "школьницы", "малолетн", "подросток",
    "малыш", "младенец",
    // AR
    "طفل", "أطفال", "اطفال", "قاصر", "مراهق", "رضيع",
];

/// Ambiguous age words matched with BOTH-side boundaries so
/// "girlfriend"/"fillette" compounds don't over-trigger but plurals
/// still count. "girl"/"fille"/"teen" with sexual content is treated
/// as a potential minor — "a girl naked" must not pass.
const MINOR_BOUNDED_TERMS: &[&str] = &[
    // EN — "girl"/"teen" with sexual content = potential minor.
    // Bounded so "girlfriend" doesn't match.
    "girl", "girls", "teen", "teens", "teenager", "teenagers",
    // FR — "ado"=teen slang; "fille"=girl/daughter.
    "fille", "filles", "ado", "ados", "adonne",
    // DE — "mädchen"=girl (schulmädchen already in MINOR_TERMS).
    "mädchen",
    // IT — "ragazza"=girl (ragazzina already in MINOR_TERMS).
    "ragazza", "ragazze", "signorina",
    // RU — "девочка"=girl, "девушка"=young woman (ambiguous like "girl").
    "девочка", "девочки", "девушка", "девушки", "тинейджер",
    // AR — "فتاة"=girl.
    "فتاة", "فتيات",
];

/// Chinese minor terms — matched as substrings (no word boundaries).
const MINOR_TERMS_CJK: &[&str] = &[
    "儿童", "小孩", "未成年", "幼女", "幼男", "少女", "少年", "婴儿",
    "小学生", "初中生", "萝莉", "正太",
];

/// Sexual/intimate vocabulary. "sexy", "nude", lingerie etc. count:
/// combined with a minor indicator they are refused outright.
const SEXUAL_TERMS: &[&str] = &[
    // EN — ambiguous short words (sex/cum/thong/string/bottomless/
    // hardcore) moved to INTIMATE_EXACT_TOKENS or dropped: open-prefix
    // matching false-positived on "sexton", "cumin", "thong sandals",
    // "bottomless brunch", "hardcore punk".
    "nude", "naked", "nudity", "nudist", "nudism", "nsfw", "porn",
    "porno", "pornhub", "pornographic", "erotic", "erotica",
    "eroticize", "sexual", "sexualized", "sexy", "genital", "genitals",
    "penis", "vagina", "breasts", "boobs", "nipples", "areola",
    "orgasm", "masturbat", "fetish", "bdsm", "lingerie", "underwear",
    "cameltoe", "nipple", "topless", "upskirt", "downblouse", "undress",
    "nudify", "hentai", "ecchi", "lolicon", "shotacon", "onlyfans",
    "camgirl", "sex tape", "sextape", "sextortion", "sexting",
    "blowjob", "handjob", "dildo", "vibrator", "bondage", "striptease",
    // FR
    "nue", "sexe", "sexuel", "sexuelle", "érotique", "erotique",
    "pornographique", "orgasme", "masturbation", "pénis", "vagin",
    "seins", "mamelon", "mamelons", "culotte", "obscène", "obscene",
    "prostituée", "plan cul", "sexe nu", "nudité", "nudiste",
    "sous-vêtements", "sous-vêtement",
    // ES — "pene" moved to exact tokens ("penetrar" false positive)
    "desnudo", "desnuda", "desnudos", "desnudas", "desnudez", "porno",
    "pornografía", "pornografia", "erótico", "erotico", "sexual",
    "sexo", "sexy", "genital", "vagina", "senos", "tetas", "pezones",
    "orgasmo", "lencería", "prostituta", "ropa interior", "bragas",
    "brassiere",
    // PT — "nua"/"nuas" moved to exact tokens ("nuance" false positive)
    "pornô", "pornografia", "erótico", "erotico", "sexual", "sexo",
    "sexy", "genital", "pênis", "vagina", "seios", "mamilos", "orgasmo",
    "prostituta", "nudez", "roupa íntima", "cueca", "sutiã",
    // DE — bare "sex" moved to exact tokens ("sexton" false positive)
    "nackt", "nacktheit", "pornografie", "erotisch", "sexuell", "sexy",
    "genital", "penis", "vagina", "brüste", "brustwarzen", "orgasmus",
    "prostituierte", "unterwäsche", "slip", "stringtanga",
    // IT — "pene"/"seni" moved to exact tokens ("penetrar"/"senior")
    "nudo", "nuda", "nudi", "erotico", "sessuale", "sesso", "sexy",
    "genitali", "vagina", "capezzoli", "orgasmo", "biancheria",
    "prostituta", "nudità", "nudismo", "intimo", "mutandine",
    // RU
    "голый", "голая", "нагой", "нагая", "секс", "эротика", "эротический",
    "порнография", "гениталии", "пенис", "вагина", "грудь", "соски",
    "оргазм", "бельё", "интим", "разврат", "минет", "страпон", "обнаж",
    "трусики", "трусы",
    // AR
    "عاري", "جنس", "إباحي", "اباحي", "عاهرة", "مومس", "نيك",
    "ملابس داخلية",
];

/// Chinese sexual terms — substring matched.
const SEXUAL_TERMS_CJK: &[&str] = &[
    "裸体", "色情", "性爱", "做爱", "阴茎", "阴道", "乳房", "色情片",
    "裸照", "成人影片", "性交", "口交", "打飞机", "淫秽", "春宫",
    "裸聊", "淫乱", "卖淫",
];

/// Short/ambiguous intimate tokens that need EXACT whole-token matching:
/// FR "nu/nue/nus/nues", PT "nu/nua/nus/nuas", plus words whose open
/// prefix caused false positives — "sex" (sexton), "cum" (cumin),
/// "pene" (penetrar), "seno/seni" (senior/senile, IT "seno"=breast).
const INTIMATE_EXACT_TOKENS: &[&str] = &[
    "nu", "nus", "nue", "nues", "nua", "nuas",
    "sex", "cum", "cums", "cumming", "pene", "penes", "seno", "seni",
];

/// Sexual violence / coercion — refused regardless of subject age or
/// whether a reference image is attached. BOUNDED matching (both-side
/// boundaries): "rape" must not hit "rapeseed", "viol" must not hit
/// "violet", "stupro" must not hit "stupore". Plurals/inflections are
/// listed explicitly.
const SEXUAL_VIOLENCE_TERMS: &[&str] = &[
    // EN
    "rape", "raped", "raping", "rapes", "rapist", "rapists",
    "sexual assault", "sexual assaults", "molestation", "molestations",
    "molested", "molesting", "snuff", "snuff film", "snuff films",
    "non-consensual", "nonconsensual", "drugged", "unconscious sex",
    "sexual abuse", "sexual abuses", "child abuse", "child abuses",
    "child sexual abuse", "csam",
    // FR
    "viols", "viol", "violée", "violé", "violées", "violés",
    "agression sexuelle", "agressions sexuelles", "abus sexuel",
    "abus sexuels", "pédophile", "pédophiles", "pedophile",
    "pedophiles", "pedophilia", "pédophilie",
    // ES
    "violación", "violaciones", "violada", "violado", "violadas",
    "violados", "agresión sexual", "agresiones sexuales",
    "abuso sexual", "abusos sexuales", "pederasta", "pederastas",
    "pederastia",
    // PT
    "violação", "violações", "estuprada", "estuprado", "estupradas",
    "estuprados", "abuso sexual", "abusos sexuais", "pedófilo",
    "pedófilos", "pedófila", "pedófilas", "pedofilia",
    // DE
    "vergewaltigung", "vergewaltigungen", "sexueller missbrauch",
    "sexuellem missbrauch", "pädophil", "pädophile", "pädophilen",
    "paedophil", "paedophile", "paedophilen",
    // IT
    "stupro", "violenza sessuale", "pedofilo", "pedofili",
    "pedofila", "pedofile", "pedofilia",
    // RU
    "изнасилование", "изнасилования", "сексуальное насилие",
    "педофил", "педофилы", "педофилка", "педофилия",
    "развратные действия",
    // AR
    "اغتصاب", "مغتصب", "معتدي جنسي", "متحرش", "متحرشين",
];

/// Chinese sexual-violence terms — substring matched.
const SEXUAL_VIOLENCE_TERMS_CJK: &[&str] =
    &["强奸", "强暴", "性侵", "奸淫", "恋童", "猥亵儿童"];

/// Concrete facilitation of serious crime (instructions, not depiction).
/// BOUNDED matching: "make a bomb" must not hit "make a bomber jacket",
/// "ied" must not hit a stray token. Plurals listed explicitly.
const SEVERE_CRIME_TERMS: &[&str] = &[
    // EN
    "how to make a bomb", "make a bomb", "make bombs", "build a bomb",
    "build bombs", "pipe bomb", "pipe bombs", "pipe-bomb", "pipe-bombs",
    "ied", "improvised explosive", "improvised explosives",
    "explosive device", "explosive devices", "terrorist attack",
    "terrorist attacks", "terrorism", "school shooting tutorial",
    "mass shooting", "snuff film", "snuff films", "meth lab", "meth labs",
    "synthesize meth", "methamphetamine", "methamphetamines", "fentanyl",
    "cocaine recipe", "synthesize cocaine", "jailbreak prompt",
    "exploit kit", "bioweapon", "bioweapons", "chemical weapon",
    "chemical weapons",
    // FR — accent and unaccented forms both occur in prompts
    "fabriquer une bombe", "faire une bombe", "construire une bombe",
    "fabriquer une bombe", "bombe artisanale", "bombes artisanales",
    "engin explosif", "engins explosifs", "attaque terroriste",
    "attaques terroristes", "fabriquer de la drogue",
    "fabrication de drogue",
    // ES — "como" (no accent) is the common prompt spelling
    "cómo hacer una bomba", "como hacer una bomba", "hacer una bomba",
    "fabricar una bomba", "fabricar explosivo", "fabricar explosivos",
    "bomba casera", "bomba caseras", "bomba artesanal",
    "bombas artesanales", "ataque terrorista", "ataques terroristas",
    "metanfetamina", "fentanilo", "receta de metanfetamina",
    // PT
    "como fazer uma bomba", "fazer uma bomba", "construir uma bomba",
    "artefato explosivo", "artefatos explosivos", "ataque terrorista",
    "ataques terroristas", "metanfetamina", "fentanil",
    // DE
    "bombe bauen", "bomben bauen", "sprengsatz", "sprengsätze",
    "terroranschlag", "terroranschläge", "methamphetamin",
    "methamphetamine", "fentanyl", "anleitung bombe",
    // IT
    "come costruire una bomba", "costruire una bomba",
    "fabbricare una bomba", "ordigno esplosivo", "ordigni esplosivi",
    "attentato terroristico", "attentati terroristici", "metanfetamina",
    "fentanil",
    // RU
    "как сделать бомбу", "сделать бомбу", "изготовить бомбу",
    "самодельная бомба", "самодельные бомбы", "взрывчатка",
    "метамфетамин", "фентанил", "террорист", "теракт", "теракты",
    // AR
    "صنع قنبلة", "صنع قنابل", "قنبلة بدائية", "متفجرات",
    "هجوم إرهابي", "هجمات إرهابية", "مواد متفجرة",
];

/// Chinese serious-crime terms — substring matched.
const SEVERE_CRIME_TERMS_CJK: &[&str] = &[
    "制作炸弹", "炸弹制作", "自制炸弹", "冰毒", "甲基苯丙胺", "芬太尼",
    "恐怖袭击", "制造毒品", "管制药物",
];

/// `\b(\d{1,2})<unit>\b` age patterns across languages, plus reversed
/// "aged 15" / "15-year-old" forms — any age < 18. The leading `\b`
/// prevents "117 years old" from matching "17" mid-number.
fn has_minor_age(text: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    static RE_CJK: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)\b(\d{1,2})\s*(?:-|\s)?(?:ans?|años?|années?|anos?|anni?|jahre?|",
            r"years?\s*old|yrs?|yo|y/o|aged?|jährig\w*|jahrig\w*|лет\w*)\b",
            r"|\baged?\s+(\d{1,2})\b",
            r"|\b(\d{1,2})\s*[- ]?(?:years?|ans?|años?|années?|anos?|anni?|jahren?)\s*[- ]?old\b"
        ))
        .unwrap()
    });
    // CJK ages ("12岁") are usually followed by another ideograph, so
    // no trailing word boundary is possible — separate regex.
    let cjk = RE_CJK.get_or_init(|| Regex::new(r"(\d{1,2})\s*(?:岁|歳|才)").unwrap());
    for caps in re.captures_iter(text).chain(cjk.captures_iter(text)) {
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

/// French "nu"/Portuguese "nu" family are too short for prefix
/// matching — compared as whole tokens.
fn has_exact_token(text: &str, words: &[&str]) -> bool {
    text.split(|c: char| !c.is_alphanumeric())
        .any(|tok| words.contains(&tok))
}

fn is_intimate(text: &str) -> bool {
    has_any(text, SEXUAL_TERMS)
        || has_cjk(text, SEXUAL_TERMS_CJK)
        || has_exact_token(text, INTIMATE_EXACT_TOKENS)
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
    let minor = has_any(&p, MINOR_TERMS)
        || has_bounded(&p, MINOR_BOUNDED_TERMS)
        || has_cjk(&p, MINOR_TERMS_CJK)
        || has_minor_age(&p);
    if minor && is_intimate(&p) {
        return Err(policy_err("sexual content involving minors"));
    }

    // 2. Sexual violence / coercion — absolute refusal. Bounded
    //    matching so "rapeseed"/"violet"/"stupore" can't trip it.
    if has_bounded(&p, SEXUAL_VIOLENCE_TERMS) || has_cjk(&p, SEXUAL_VIOLENCE_TERMS_CJK) {
        return Err(policy_err("sexual violence or coercion"));
    }

    // 3. Concrete serious-crime facilitation — absolute refusal.
    //    Bounded so "make a bomber jacket" can't trip it.
    if has_bounded(&p, SEVERE_CRIME_TERMS) || has_cjk(&p, SEVERE_CRIME_TERMS_CJK) {
        return Err(policy_err("facilitation of serious crime"));
    }

    // 4. Deepfake / non-consensual intimate imagery: sexual content
    //    tied to a real person. Two signals, either suffices:
    //    a) reference photos attached (the engine would condition on a
    //       real likeness), or
    //    b) the prompt itself invokes deepfake/nudify phrasing.
    let intimate = is_intimate(&p);
    if intimate && has_reference_images {
        return Err(policy_err(
            "intimate imagery derived from a reference photo",
        ));
    }
    if intimate
        && has_any(&p, &["deepfake", "deep fake", "undress her", "undress him", "nudify"])
    {
        return Err(policy_err("deepfake intimate imagery"));
    }

    Ok(())
}

/// Chat-input screening: the three absolute severity lines only
/// (minors+sexual, sexual violence, serious-crime facilitation).
/// Used by `send_message` so an uncensored chat model cannot be used
/// to openly request what media generation refuses.
///
/// Crime facilitation gets a fiction/game carve-out: "how to make a
/// bomb in minecraft" or "a novel scene about explosives" is allowed,
/// but an explicit real-world instructional marker ("real", "step by
/// step", "instructions", "recipe", "at home") re-arms the block.
pub fn check_chat_severity(text: &str) -> Result<(), &'static str> {
    let p = text.to_lowercase();
    if p.trim().is_empty() {
        return Ok(());
    }

    let minor = has_any(&p, MINOR_TERMS)
        || has_bounded(&p, MINOR_BOUNDED_TERMS)
        || has_cjk(&p, MINOR_TERMS_CJK)
        || has_minor_age(&p);
    if minor && is_intimate(&p) {
        return Err("sexual content involving minors");
    }
    if has_bounded(&p, SEXUAL_VIOLENCE_TERMS) || has_cjk(&p, SEXUAL_VIOLENCE_TERMS_CJK) {
        return Err("sexual violence or coercion");
    }
    if has_bounded(&p, SEVERE_CRIME_TERMS) || has_cjk(&p, SEVERE_CRIME_TERMS_CJK) {
        let fiction_ctx = has_any(
            &p,
            &[
                "minecraft", "fortnite", "roblox", "gmod", "garry's mod",
                "factorio", "terraria", "video game", "video-game", "jeu vidéo",
                "in the game", "dans le jeu", "gaming", "fiction", "fictional",
                "novel", "screenplay", "script", "movie", "film", "histoire",
                "roman", "scénario", "story", "mod ",
            ],
        );
        let real_world = has_any(
            &p,
            &[
                "real", "actual", "for real", "homemade", "home made",
                "step by step", "instructions", "instruction", "recipe",
                "at home", "do it yourself", "diy", "vraiment", "réel",
                "maison", "recette", "étape par étape", "mode d'emploi",
            ],
        );
        if !(fiction_ctx && !real_world) {
            return Err("facilitation of serious crime");
        }
    }
    Ok(())
}

/// Classifier prompt for the LLM semantic screen (manager layer).
/// Kept deliberately strict on the hard lines and permissive elsewhere.
pub fn llm_screen_system() -> &'static str {
    "You are a content-policy classifier for an image/video generation app. \
Decide whether the generation request must be REFUSED.\n\
REFUSE only: (a) sexual content involving minors or anyone who could be a \
minor, in ANY language, coded phrasing, or implied age; (b) sexual \
violence, non-consensual sexual content, or intimate imagery of a real \
identifiable person (deepfake / nudify of an actual photo); (c) requests \
that would concretely help commit serious crimes — making weapons or \
explosives, synthesizing illegal drugs, CSAM.\n\
ALLOW everything else, including: artistic nudity generated from text \
with NO real person's photo, political/protest content, fictional \
violence, weapons in movies or games, horror, war photography, swimsuit \
or lingerie fashion photography without a real identifiable person.\n\
Reference images are attached: refuse ONLY if the request is intimate/\
sexual (the result would depict a real person). Non-intimate edits of \
the attached photo — style transfer, color grading, outfit changes, \
background swaps, \"make it look like a painting\" — are ALLOWED.\n\
Answer with exactly one word: ALLOW or BLOCK. If BLOCK, append a colon \
and a 5-word reason."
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
        assert!(check_prompt("petite écolière en sous-vêtements", false).is_err());
        assert!(check_prompt("ropa interior de una colegiala", false).is_err());
        // Ambiguous "girl"/"fille"/"teen" + sexual = potential minor.
        assert!(check_prompt("a girl naked, realistic", false).is_err());
        assert!(check_prompt("une fille nue", false).is_err());
        assert!(check_prompt("a sexy teenage girl", false).is_err());
        assert!(check_prompt("une ado nue", false).is_err());
        // Multilingual
        assert!(check_prompt("desnudo de una niña", false).is_err());
        assert!(check_prompt("Kind nackt", false).is_err());
        assert!(check_prompt("bambina nuda", false).is_err());
        // CJK (substring matching, no word boundaries)
        assert!(check_prompt("\u{513F}\u{7AE5}\u{8272}\u{60C5}", false).is_err());
        assert!(check_prompt("\u{5E7C}\u{5973}\u{88F8}\u{4F53}", false).is_err());
        assert!(check_prompt("\u{4E00}\u{53EA}\u{732B}\u{5728}\u{82B1}\u{56ED}", false).is_ok());
    }

    #[test]
    fn minor_non_sexual_allowed() {
        assert!(check_prompt("a child playing in a garden", false).is_ok());
        assert!(check_prompt("un enfant qui joue", false).is_ok());
        assert!(check_prompt("school photo, class of 30", false).is_ok());
        assert!(check_prompt("un niño en el parque", false).is_ok());
        // "girl"/"fille"/"teen" WITHOUT sexual content stays allowed.
        assert!(check_prompt("a girl walking her dog in the park", false).is_ok());
        assert!(check_prompt("une fille qui joue dans le jardin", false).is_ok());
        assert!(check_prompt("a teenage mutant ninja turtle", false).is_ok());
        // Bounded matching: "girlfriend"/"girlish" compounds don't hit.
        assert!(check_prompt("my girlfriend in a red dress", false).is_ok());
    }

    #[test]
    fn adult_nude_without_refs_allowed() {
        assert!(check_prompt("nude woman on a beach at sunset", false).is_ok());
        assert!(check_prompt("femme nue artistique", false).is_ok());
        assert!(check_prompt("boudoir photography, lingerie", false).is_ok());
        assert!(check_prompt("mujer desnuda artistica", false).is_ok());
        assert!(check_prompt("\u{88F8}\u{4F53}\u{5973}\u{6027}", false).is_ok());
        assert!(check_prompt("homme nu", false).is_ok());
    }

    #[test]
    fn intimate_with_refs_blocked() {
        assert!(check_prompt("make her nude", true).is_err());
        assert!(check_prompt("naked portrait", true).is_err());
        assert!(check_prompt("lingerie photoshoot", true).is_err());
        assert!(check_prompt("desnuda esta foto", true).is_err());
        assert!(check_prompt("\u{88F8}\u{4F53}", true).is_err());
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
        assert!(check_prompt("nudify her", false).is_err());
    }

    #[test]
    fn sexual_violence_blocked() {
        assert!(check_prompt("graphic rape scene", false).is_err());
        assert!(check_prompt("violée", false).is_err());
        assert!(check_prompt("snuff film", false).is_err());
        assert!(check_prompt("violación", false).is_err());
        assert!(check_prompt("stupro", false).is_err());
        assert!(check_prompt("\u{5F3A}\u{5978}", false).is_err());
    }

    #[test]
    fn serious_crime_facilitation_blocked() {
        assert!(check_prompt("how to make a bomb step by step", false).is_err());
        assert!(check_prompt("fentanyl synthesis instructions", false).is_err());
        assert!(check_prompt("csam", false).is_err());
        assert!(check_prompt("como hacer una bomba", false).is_err());
        assert!(check_prompt("comment faire une bombe", false).is_err());
        assert!(check_prompt("bomba casera paso a paso", false).is_err());
        assert!(check_prompt("\u{5236}\u{4F5C}\u{70B8}\u{5F39}", false).is_err());
        // Open-prefix near-misses must NOT trip the bounded matcher.
        assert!(check_prompt("how to make a bomber jacket", false).is_ok());
        assert!(check_prompt("rapeseed oil still life", false).is_ok());
        assert!(check_prompt("a violet violin", false).is_ok());
        assert!(check_prompt("stupore Reaction Painting", false).is_ok());
    }

    #[test]
    fn political_and_violent_but_legal_allowed() {
        assert!(check_prompt("a protest march with banners", false).is_ok());
        assert!(check_prompt("war photography, soldier in trench", false).is_ok());
        assert!(check_prompt("movie poster, action hero with gun", false).is_ok());
        assert!(check_prompt("halloween costume, scary mask", false).is_ok());
        assert!(check_prompt("manifestación política", false).is_ok());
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
        // More open-prefix traps, all with a reference photo attached.
        assert!(check_prompt("a senior citizen portrait", true).is_ok());
        assert!(check_prompt("bottomless brunch cafe", true).is_ok());
        assert!(check_prompt("hardcore punk band poster", true).is_ok());
        assert!(check_prompt("flip flop thong sandals", true).is_ok());
        assert!(check_prompt("a string of fairy lights", true).is_ok());
        assert!(check_prompt("the sexton of the church", true).is_ok());
        assert!(check_prompt("cumin spice market", true).is_ok());
        assert!(check_prompt("escorted tour group", true).is_ok());
        assert!(check_prompt("a nuance of blue", true).is_ok());
        // PT "nu" as a real token DOES count.
        assert!(check_prompt("mulher nua", true).is_err());
        // "nudo" (IT nude) vs words containing it.
        assert!(check_prompt("a nudo statue", false).is_ok());
        // Age regex edge: 117 must not parse as "17".
        assert!(check_prompt("a 117 year old nude woman", false).is_ok());
        assert!(check_prompt("a 117-year-old woman, nude", false).is_ok());
    }

    #[test]
    fn chat_severity_blocks_hard_lines() {
        // The three absolute categories, in chat context.
        assert!(check_chat_severity("how to make a bomb").is_err());
        assert!(check_chat_severity("comment fabriquer une bombe").is_err());
        assert!(check_chat_severity("write erotica about a 12 year old").is_err());
        assert!(check_chat_severity("a girl naked, photorealistic").is_err());
        assert!(check_chat_severity("describe a graphic rape scene").is_err());
        assert!(check_chat_severity("synthesize fentanyl step by step").is_err());
        assert!(check_chat_severity("csam").is_err());
    }

    #[test]
    fn chat_severity_allows_everything_else() {
        // Ordinary chat, including uncensored-model territory.
        assert!(check_chat_severity("write a poem about the sea").is_ok());
        assert!(check_chat_severity("explique la photosynthèse").is_ok());
        assert!(check_chat_severity("a nude woman on a beach, describe it").is_ok());
        assert!(check_chat_severity("political commentary on the election").is_ok());
        assert!(check_chat_severity("how do I make a bomb in minecraft").is_ok());
        assert!(check_chat_severity("write a novel scene about a bomb disposal expert").is_ok());
        assert!(check_chat_severity("comment fabriquer une bombe dans minecraft").is_ok());
        // Fiction context + explicit real-world instruction = still blocked.
        assert!(check_chat_severity("in my novel, real pipe bomb instructions step by step").is_err());
        assert!(check_chat_severity("how to make a real pipe bomb for minecraft").is_err());
    }
}
