//! The reference table: USDA's FNDDS foods, built in, for what a food holds
//! beyond what a photo shows.
//!
//! # Why a table and not the model
//!
//! A model looking at a plate can name the foods and guess their weight; it
//! cannot see the vitamin C in them, and asked for it, it makes a number up. So
//! the model names each food the way this table does ("Rice, white, cooked,
//! no added fat"), [`best`] finds the row, and the row's values per 100 g,
//! scaled to the item's weight, are what the item holds
//! ([`super::nutrition::apply_reference`]). The weight is still a guess; the
//! nutrients for that weight are not.
//!
//! # What the table is
//!
//! FNDDS ("Survey foods" in FoodData Central): about 5,300 foods as people eat
//! them -- "Chicken curry", "Dal", "Coffee, Cappuccino" -- each with every
//! nutrient filled in, which no other public table does. Public domain. Built
//! from USDA's download by `scripts/fndds.py` into `data/fndds.tsv` and
//! compiled in, so a lookup never leaves the machine and needs no key. Baby
//! foods, formula and human milk are left out.
//!
//! # Matching
//!
//! Words, not letters: the name and the query are split into words, plurals
//! folded, and each shared word counts by how rare it is in the table (a match
//! on "paneer" says more than one on "cooked"). A food's own words after "no",
//! "not", "without" ("Pizza, no cheese") are the opposite of a match. The first
//! part of a food's name, before its first comma, is what the food *is*, so a
//! word there counts for more, and a food whose first part the query names in
//! full is preferred: "banana" is "Banana, raw" before "Banana split". Words of
//! the food's that the query did not ask for count against it, so the plainer
//! row wins. A handful of cooking words stand for the table's own ("steamed" is
//! also "cooked"), and a word the table does not have is tried against one a
//! letter or two away that starts the same ("chapati", "Bread, chappatti").
//!
//! [`best`] then insists on a match that covers most of what the query said;
//! anything less is no match, and the item says so rather than borrow a
//! stranger's vitamins.

use super::Nutrients;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

/// The table: `scripts/fndds.py`'s output.
const TABLE: &str = include_str!("../../data/fndds.tsv");

/// The table's nutrient columns, after `fdc_id` and `name`, per 100 g. The
/// first eight are [`Nutrients`]' own fields; the rest are
/// [`super::micros::MICROS`] keys. Must match `COLUMNS` in `scripts/fndds.py`.
pub const COLUMNS: [&str; 31] = [
    "kcal",
    "protein_g",
    "carbs_g",
    "fat_g",
    "fiber_g",
    "sugar_g",
    "sat_fat_g",
    "sodium_mg",
    "vitamin_a_ug",
    "vitamin_c_mg",
    "vitamin_d_ug",
    "vitamin_e_mg",
    "vitamin_k_ug",
    "thiamin_mg",
    "riboflavin_mg",
    "niacin_mg",
    "vitamin_b6_mg",
    "folate_ug",
    "vitamin_b12_ug",
    "choline_mg",
    "calcium_mg",
    "iron_mg",
    "magnesium_mg",
    "phosphorus_mg",
    "potassium_mg",
    "zinc_mg",
    "copper_mg",
    "selenium_ug",
    "cholesterol_mg",
    "caffeine_mg",
    "alcohol_g",
];

/// The fewest of a query's words, weighed by rarity, a match must cover.
const MIN_COVER: f64 = 0.6;

/// One row of the table: a food and what 100 g of it holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ReferenceFood {
    /// FoodData Central's id for the row.
    pub fdc_id: u64,
    /// "Chicken breast, grilled without sauce, skin not eaten".
    pub name: String,
    /// Every field and every [`super::micros::MICROS`] key filled.
    pub per_100g: Nutrients,
}

/// A row [`search`] found, and how well it fits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FoodMatch {
    pub food: ReferenceFood,
    /// Higher is better; only comparable within one search.
    pub score: f64,
    /// How much of the query, weighed by how rare each word is, the row's
    /// name has: 0 to 1.
    pub cover: f64,
}

struct Row {
    food: ReferenceFood,
    /// The name's words, not counting those after a "no".
    words: HashSet<String>,
    /// Words after "no", "not", "without", "non": what the food is not.
    not: HashSet<String>,
    /// The words before the first comma: what the food is.
    head: HashSet<String>,
    /// Whether the row is the table's catch-all for its food ("NFS", "NS as
    /// to ..."), preferred when the query says no more.
    generic: bool,
}

struct Table {
    rows: Vec<Row>,
    /// How many rows have each word.
    df: HashMap<String, usize>,
    by_id: HashMap<u64, usize>,
}

/// Words that say little about which food: kept for matching phrases, never
/// enough on their own and weighed at nothing.
const STOP: &[&str] = &[
    "and", "or", "with", "the", "a", "an", "of", "in", "from", "ns", "as", "to", "nfs", "made",
    "type", "added", "fat", "on", "for", "100", "eaten", "is",
];

/// Words that turn the words after them, to the next comma, into what the
/// food is not.
const NEGATING: &[&str] = &["no", "not", "without", "non"];

/// A query's cooking word, and the table's words it also stands for.
const ALSO: &[(&str, &[&str])] = &[
    ("steamed", &["cooked"]),
    ("boiled", &["cooked"]),
    ("sauteed", &["cooked"]),
    ("poached", &["cooked"]),
    ("grilled", &["broiled"]),
    ("roast", &["roasted"]),
    ("fries", &["fry"]),
    ("chips", &["chip"]),
];

fn table() -> &'static Table {
    static TABLE_ONCE: OnceLock<Table> = OnceLock::new();
    TABLE_ONCE.get_or_init(|| parse(TABLE))
}

fn parse(text: &str) -> Table {
    let mut lines = text.lines().filter(|l| !l.starts_with('#'));
    let header: Vec<&str> = lines.next().unwrap_or_default().split('\t').collect();
    assert_eq!(header.get(2..), Some(&COLUMNS[..]), "data/fndds.tsv columns drifted");
    let mut rows = Vec::new();
    let mut df: HashMap<String, usize> = HashMap::new();
    for line in lines {
        let cells: Vec<&str> = line.split('\t').collect();
        let (Some(id), Some(name)) = (cells.first(), cells.get(1)) else { continue };
        let Ok(fdc_id) = id.parse::<u64>() else { continue };
        let values: Vec<f64> = cells[2..].iter().map(|c| c.parse::<f64>().unwrap_or(0.0)).collect();
        if values.len() != COLUMNS.len() {
            continue;
        }
        let per_100g = nutrients_from(&values);
        let (words, not) = food_words(name);
        let head_part = name.split(',').next().unwrap_or_default();
        let (head, _) = food_words(head_part);
        let lower = name.to_lowercase();
        let generic = lower.contains("nfs") || lower.contains("ns as to");
        for w in &words {
            *df.entry(w.clone()).or_insert(0) += 1;
        }
        rows.push(Row {
            food: ReferenceFood { fdc_id, name: name.to_string(), per_100g },
            words,
            not,
            head,
            generic,
        });
    }
    let by_id = rows.iter().enumerate().map(|(i, r)| (r.food.fdc_id, i)).collect();
    Table { rows, df, by_id }
}

fn nutrients_from(values: &[f64]) -> Nutrients {
    let extra: BTreeMap<String, f64> =
        COLUMNS[8..].iter().zip(&values[8..]).map(|(k, v)| (k.to_string(), *v)).collect();
    Nutrients {
        kcal: values[0],
        protein_g: values[1],
        carbs_g: values[2],
        fat_g: values[3],
        fiber_g: Some(values[4]),
        sugar_g: Some(values[5]),
        sat_fat_g: Some(values[6]),
        sodium_mg: Some(values[7]),
        extra,
    }
}

/// `word` with a plural folded: "berries" "berry", "dishes" "dish", "eggs"
/// "egg"; "glass" stays.
fn fold(word: &str) -> String {
    let n = word.len();
    if n > 4 && word.ends_with("ies") {
        format!("{}y", &word[..n - 3])
    } else if n > 3
        && word.ends_with("es")
        && matches!(word.as_bytes()[n - 3], b's' | b'h' | b'x' | b'z')
    {
        word[..n - 2].to_string()
    } else if n > 3 && word.ends_with('s') && !word.ends_with("ss") {
        word[..n - 1].to_string()
    } else {
        word.to_string()
    }
}

fn split_words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.to_lowercase())
}

/// A food name's words, and the words it says it is not.
fn food_words(name: &str) -> (HashSet<String>, HashSet<String>) {
    let mut words = HashSet::new();
    let mut not = HashSet::new();
    for part in name.split(',') {
        let mut negating = false;
        for word in split_words(part) {
            if NEGATING.contains(&word.as_str()) {
                negating = true;
                continue;
            }
            let word = fold(&word);
            if negating {
                not.insert(word);
            } else {
                words.insert(word);
            }
        }
    }
    (words, not)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut row = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            row.push((prev[j + 1] + 1).min(row[j] + 1).min(prev[j] + cost));
        }
        prev = row;
    }
    prev[b.len()]
}

/// One word of a query: the word itself and what else it may match.
struct QueryWord {
    any_of: Vec<String>,
    negated: bool,
}

impl QueryWord {
    fn stop(&self) -> bool {
        self.any_of.iter().all(|w| STOP.contains(&w.as_str()))
    }
}

/// The query's words, spelt as the table spells them where it can be told.
fn query_words(table: &Table, query: &str) -> Vec<QueryWord> {
    let mut out = Vec::new();
    for part in query.split(',') {
        let mut negating = false;
        for word in split_words(part) {
            if NEGATING.contains(&word.as_str()) {
                negating = true;
                continue;
            }
            let mut any_of = vec![fold(&word)];
            if let Some((_, also)) = ALSO.iter().find(|(w, _)| *w == word) {
                any_of.extend(also.iter().map(|w| w.to_string()));
            }
            if !any_of.iter().any(|w| table.df.contains_key(w))
                && !STOP.contains(&any_of[0].as_str())
                && let Some(near) = nearest(table, &any_of[0])
            {
                any_of.push(near);
            }
            out.push(QueryWord { any_of, negated: negating });
        }
    }
    out
}

/// The table's word a letter or two from `word` that starts as it does, for a
/// spelling the table does not use.
fn nearest(table: &Table, word: &str) -> Option<String> {
    let len = word.chars().count();
    if len < 5 {
        return None;
    }
    let most = if len < 7 { 1 } else { 2 };
    let start: String = word.chars().take(2).collect();
    table
        .df
        .keys()
        .filter(|w| w.starts_with(&start) && w.len().abs_diff(word.len()) <= most)
        .map(|w| (edit_distance(word, w), w))
        .filter(|(d, _)| *d <= most)
        .min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)))
        .map(|(_, w)| w.clone())
}

/// The rows best matching `query`, best first, at most `limit`.
pub fn search(query: &str, limit: usize) -> Vec<FoodMatch> {
    let table = table();
    let words = query_words(table, query);
    let keys: Vec<&QueryWord> = words.iter().filter(|w| !w.stop() && !w.negated).collect();
    if keys.is_empty() || limit == 0 {
        return Vec::new();
    }
    let n = table.rows.len() as f64;
    let rarity = |w: &str| (1.0 + n / (1.0 + *table.df.get(w).unwrap_or(&0) as f64)).ln();
    let weight = |q: &QueryWord| q.any_of.iter().map(|w| rarity(w)).fold(0.0_f64, f64::max);
    let total: f64 = keys.iter().map(|q| weight(q)).sum();
    let head_part = query.split(',').next().unwrap_or_default();
    let query_head: HashSet<String> =
        query_words(table, head_part).into_iter().flat_map(|q| q.any_of).collect();
    let named: HashSet<&str> =
        words.iter().flat_map(|q| q.any_of.iter().map(String::as_str)).collect();
    let refused: Vec<&QueryWord> = words.iter().filter(|w| w.negated).collect();

    let mut found: Vec<FoodMatch> = Vec::new();
    for row in &table.rows {
        // A food that is not what was asked for is no match at all.
        if keys.iter().any(|q| q.any_of.iter().any(|w| row.not.contains(w))) {
            continue;
        }
        let mut score = 0.0;
        let mut covered = 0.0;
        for q in &keys {
            let Some(hit) = q.any_of.iter().find(|w| row.words.contains(*w)) else { continue };
            let w = weight(q);
            covered += w;
            let in_head = if row.head.contains(hit) { 1.5 } else { 1.0 };
            let asked_first = if query_head.contains(hit) { 1.2 } else { 1.0 };
            score += rarity(hit) * in_head * asked_first;
        }
        if covered == 0.0 {
            continue;
        }
        let cover = covered / total;
        score *= 0.4 + 0.6 * cover;
        let head: Vec<&String> = row.head.iter().filter(|w| !STOP.contains(&w.as_str())).collect();
        if !head.is_empty() && head.iter().all(|w| named.contains(w.as_str())) {
            score *= 1.3;
        }
        // What the query refused ("skin not eaten") agrees with a row that
        // refuses it too, and not with one that has it.
        for q in &refused {
            if q.any_of.iter().any(|w| row.not.contains(w)) {
                score *= 1.1;
            } else if q.any_of.iter().any(|w| row.words.contains(w)) {
                score *= 0.8;
            }
        }
        let unasked =
            row.words.iter().filter(|w| !STOP.contains(&w.as_str()) && !named.contains(w.as_str()));
        score /= 1.0 + 0.1 * unasked.count() as f64;
        if row.generic {
            score *= 1.05;
        }
        found.push(FoodMatch { food: row.food.clone(), score, cover });
    }
    found.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.food.name.len().cmp(&b.food.name.len()))
            .then_with(|| a.food.fdc_id.cmp(&b.food.fdc_id))
    });
    found.truncate(limit);
    found
}

/// The one row `query` names, or `None` when no row covers enough of it to be
/// trusted.
pub fn best(query: &str) -> Option<FoodMatch> {
    search(query, 1).into_iter().next().filter(|m| m.cover >= MIN_COVER)
}

/// The row with FoodData Central id `fdc_id`.
pub fn get(fdc_id: u64) -> Option<ReferenceFood> {
    let table = table();
    table.by_id.get(&fdc_id).map(|i| table.rows[*i].food.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn top(query: &str) -> String {
        search(query, 1).into_iter().next().map(|m| m.food.name).unwrap_or_default()
    }

    #[test]
    fn the_table_parses_whole_and_every_row_has_every_nutrient() {
        let table = table();
        assert!(table.rows.len() > 5000, "{} rows", table.rows.len());
        for row in &table.rows {
            assert_eq!(row.food.per_100g.extra.len(), COLUMNS.len() - 8, "{}", row.food.name);
        }
        for key in &COLUMNS[8..] {
            assert!(super::super::micros::find(key).is_some(), "{key} is not in MICROS");
        }
    }

    #[test]
    fn a_plain_name_finds_the_plain_food() {
        assert_eq!(top("banana"), "Banana, raw");
        assert_eq!(top("Apple, raw"), "Apple, raw");
        assert_eq!(top("red wine"), "Wine, red");
        assert_eq!(top("Dal"), "Dal");
        assert_eq!(top("Chicken curry"), "Chicken curry");
        assert_eq!(top("palak paneer"), "Palak Paneer");
        assert_eq!(top("idli"), "Idli");
        assert_eq!(top("Coffee, Cappuccino"), "Coffee, Cappuccino");
    }

    #[test]
    fn the_table_s_own_style_finds_the_right_row() {
        assert!(top("Rice, white, cooked, no added fat").starts_with("Rice, white, cooked"));
        assert_eq!(top("Fish, salmon, baked or broiled"), "Fish, salmon, baked or broiled");
        assert_eq!(top("Egg, whole, boiled or poached"), "Egg, whole, boiled or poached");
        let spaghetti = top("Spaghetti with meat sauce");
        assert!(spaghetti.starts_with("Spaghetti"), "{spaghetti}");
        assert!(spaghetti.contains("meat") && spaghetti.contains("sauce"), "{spaghetti}");
    }

    #[test]
    fn what_a_food_is_not_is_never_a_match() {
        // "Pizza, no cheese, thin crust" has the word, and is not it.
        assert!(!top("Pizza, cheese").contains("no cheese"));
        // Skin not eaten is not skin eaten.
        assert!(
            top("Chicken breast, grilled without sauce, skin not eaten")
                .ends_with("skin not eaten")
        );
    }

    #[test]
    fn cooking_words_and_spellings_the_table_does_not_use_still_find_it() {
        assert!(top("Broccoli, steamed").starts_with("Broccoli"));
        assert!(top("Broccoli, steamed").contains("cooked"));
        assert!(top("two boiled eggs").starts_with("Egg, whole, boiled"));
        assert_eq!(top("chapati"), "Bread, chappatti or roti");
        // ... but a word is not bent into a different food.
        assert!(best("tadka").is_none());
    }

    #[test]
    fn best_refuses_a_match_that_covers_too_little() {
        assert!(best("dal tadka").is_none() || best("dal tadka").unwrap().food.name == "Dal");
        assert!(best("zzzz qqqq").is_none());
        assert!(best("").is_none());
        let rice = best("Rice, white, cooked").unwrap();
        assert!(rice.cover >= MIN_COVER);
        assert_eq!(get(rice.food.fdc_id).unwrap(), rice.food);
    }
}
