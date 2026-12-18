//! Checking a meal estimate's arithmetic: whether an item's energy and its
//! macronutrients agree, and the doubt written on one where they do not.
//!
//! Energy in a plate is not always the sum of 4 kcal a gram of protein or
//! carbohydrate and 9 of fat: fibre, alcohol and rounding account for a good
//! deal, and in a way that is right more often than wrong. So the check
//! catches what cannot be right, not what differs by a few percent. An
//! alcoholic drink may hold energy beyond its macronutrients, and is held to
//! the arithmetic one way only.

use super::Nutrients;

/// What an item's energy may differ from its nutrients' (4 kcal a gram of
/// protein or carbohydrate, 9 of fat) before it is marked for a look: the
/// larger of this many kilocalories and this share of the energy. Fibre,
/// alcohol and rounding account for a good deal on a real plate, so the check
/// catches the arithmetic that cannot be right and nothing finer.
pub const AGREE_KCAL: f64 = 40.0;
pub const AGREE_SHARE: f64 = 0.35;

/// The doubt put on an item whose energy and nutrients cannot both be right.
pub const DISAGREE: &str = "energy and nutrients disagree";

/// Words that make an item a drink with alcohol in it. Alcohol is 7 kcal a
/// gram and is none of protein, carbohydrate or fat, so such a drink holds
/// more energy than its nutrients add up to, rightly: a glass of wine is 125
/// kcal and 4 g of carbohydrate.
pub const ALCOHOL: &[&str] = &[
    "wine",
    "beer",
    "cider",
    "sake",
    "spirit",
    "whisky",
    "whiskey",
    "bourbon",
    "scotch",
    "vodka",
    "gin",
    "rum",
    "tequila",
    "liqueur",
    "cocktail",
    "champagne",
    "prosecco",
    "margarita",
    "martini",
    "mojito",
    "brandy",
    "cognac",
    "lager",
    "ale",
    "stout",
    "mead",
    "sherry",
    "vermouth",
    "mimosa",
    "sangria",
    "spritz",
];

/// The energy the protein, carbohydrate and fat of `n` add up to.
pub fn energy_of(n: &Nutrients) -> f64 {
    4.0 * n.protein_g + 4.0 * n.carbs_g + 9.0 * n.fat_g
}

/// Whether an item's energy and its nutrients agree, to within what fibre,
/// alcohol and rounding can account for.
pub fn energy_agrees(n: &Nutrients) -> bool {
    (n.kcal - energy_of(n)).abs() <= AGREE_KCAL.max(AGREE_SHARE * n.kcal)
}

/// Whether `name` names a drink with alcohol in it: any of its words (a
/// plural is its singular) is one of [`ALCOHOL`]. Whole words, so ginger is
/// not gin and kale is not ale.
pub fn is_alcoholic(name: &str) -> bool {
    name.to_lowercase().split(|c: char| !c.is_alphabetic()).any(|word| {
        ALCOHOL.contains(&word) || word.strip_suffix('s').is_some_and(|w| ALCOHOL.contains(&w))
    })
}

/// [`energy_agrees`] for the item called `name`. An alcoholic drink may hold
/// more energy than its nutrients account for, so only nutrients that add up
/// to more than its energy are a disagreement; anything else is held to the
/// arithmetic both ways.
pub fn energy_agrees_for(name: &str, n: &Nutrients) -> bool {
    if is_alcoholic(name) {
        energy_of(n) - n.kcal <= AGREE_KCAL.max(AGREE_SHARE * n.kcal)
    } else {
        energy_agrees(n)
    }
}

/// `said`, the model's own doubt, with ours added when the numbers cannot all
/// be right. The numbers are never rewritten: which of them is wrong is the
/// person's to say, and they are told where to look.
pub fn doubt_for(said: String, name: &str, n: &Nutrients) -> String {
    if energy_agrees_for(name, n) {
        said
    } else if said.is_empty() {
        DISAGREE.to_string()
    } else {
        format!("{said}; {DISAGREE}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn energy_agrees_to_within_what_fibre_and_rounding_account_for() {
        let n = |kcal, protein_g, carbs_g, fat_g| Nutrients {
            kcal,
            protein_g,
            carbs_g,
            fat_g,
            ..Nutrients::default()
        };
        // 4 x 20 + 4 x 30 + 9 x 10 = 290, and 35 % of the energy is allowed.
        assert!(energy_agrees(&n(290.0, 20.0, 30.0, 10.0)));
        assert!(energy_agrees(&n(440.0, 20.0, 30.0, 10.0)), "150 of 440 is within a third");
        assert!(!energy_agrees(&n(460.0, 20.0, 30.0, 10.0)), "170 of 460 is not");
        // A small item has at least 40 kcal of slack: 4 x 5 + 4 x 5 = 40.
        assert!(energy_agrees(&n(80.0, 5.0, 5.0, 0.0)));
        assert!(!energy_agrees(&n(100.0, 5.0, 5.0, 0.0)));
        // A big item gets a share of its own energy: 35 % of 1200 is 420.
        assert!(energy_agrees(&n(800.0, 40.0, 60.0, 40.0)), "760 against 800");
        assert!(!energy_agrees(&n(1200.0, 40.0, 60.0, 40.0)), "440 short");
        // Water has no energy and no nutrients: nothing disagrees.
        assert!(energy_agrees(&n(0.0, 0.0, 0.0, 0.0)));
        // Cooking fat in a dish with its macros left off is the usual mistake.
        assert!(!energy_agrees(&n(250.0, 0.0, 0.0, 0.0)));
    }

    #[test]
    fn a_name_is_alcoholic_by_a_whole_word_singular_or_plural() {
        for yes in ["Red wine", "Wines", "Pale ale", "IPA beer", "Mojito", "Whisky, neat", "Gin"] {
            assert!(is_alcoholic(yes), "{yes}");
        }
        for no in ["Ginger cake", "Kale", "Rump steak", "Grape juice", "Coffee", ""] {
            assert!(!is_alcoholic(no), "{no}");
        }
    }

    #[test]
    fn a_doubt_is_added_only_when_the_numbers_disagree() {
        let good = Nutrients {
            kcal: 290.0,
            protein_g: 20.0,
            carbs_g: 30.0,
            fat_g: 10.0,
            ..Default::default()
        };
        assert_eq!(doubt_for(String::new(), "Dal", &good), "");
        assert_eq!(doubt_for("paneer or tofu".into(), "Dal", &good), "paneer or tofu");
        let bad = Nutrients {
            kcal: 300.0,
            protein_g: 10.0,
            carbs_g: 10.0,
            fat_g: 2.0,
            ..Default::default()
        };
        assert_eq!(doubt_for(String::new(), "Odd stew", &bad), DISAGREE);
        assert_eq!(doubt_for("lentils".into(), "Odd stew", &bad), format!("lentils; {DISAGREE}"));
    }

    #[test]
    fn a_drink_with_alcohol_may_hold_more_energy_than_its_nutrients() {
        let wine = Nutrients {
            kcal: 125.0,
            protein_g: 0.1,
            carbs_g: 4.0,
            fat_g: 0.0,
            ..Default::default()
        };
        assert!(energy_agrees_for("Red wine", &wine));
        assert!(!energy_agrees_for("Chicken soup", &wine));
        let too_much = Nutrients {
            kcal: 30.0,
            protein_g: 0.0,
            carbs_g: 20.0,
            fat_g: 0.0,
            ..Default::default()
        };
        assert!(!energy_agrees_for("White wine", &too_much));
    }
}
