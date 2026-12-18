#!/usr/bin/env python3
"""Build crates/jatayu-core/data/fndds.tsv from USDA's FNDDS ("Survey foods").

FNDDS is the table of foods as people eat them -- "Chicken curry", "Dal",
"Coffee, Cappuccino" -- each with all 65 of its nutrients filled in, which is
what a photo of a plate needs. It is public domain (CC0), from FoodData Central:

    https://fdc.nal.usda.gov/download-datasets
    FoodData_Central_survey_food_csv_<date>.zip

Unzip it into an empty folder, then:

    python3 -I scripts/fndds.py <unzipped folder> crates/jatayu-core/data/fndds.tsv

The output keeps only the nutrients the app knows (see `COLUMNS`, which must
match `jatayu_core::health::reference::COLUMNS`), per 100 g, and leaves out
baby foods, infant formula and human milk. The first line is a comment naming
the release; the second the columns.
"""

import csv
import os
import sys

# (column, FNDDS nutrient number). The first eight are `Nutrients`' own fields;
# the rest go to `Nutrients::extra` under these names.
COLUMNS = [
    ("kcal", "208"),
    ("protein_g", "203"),
    ("carbs_g", "205"),
    ("fat_g", "204"),
    ("fiber_g", "291"),
    ("sugar_g", "269"),
    ("sat_fat_g", "606"),
    ("sodium_mg", "307"),
    ("vitamin_a_ug", "320"),
    ("vitamin_c_mg", "401"),
    ("vitamin_d_ug", "328"),
    ("vitamin_e_mg", "323"),
    ("vitamin_k_ug", "430"),
    ("thiamin_mg", "404"),
    ("riboflavin_mg", "405"),
    ("niacin_mg", "406"),
    ("vitamin_b6_mg", "415"),
    ("folate_ug", "435"),
    ("vitamin_b12_ug", "418"),
    ("choline_mg", "421"),
    ("calcium_mg", "301"),
    ("iron_mg", "303"),
    ("magnesium_mg", "304"),
    ("phosphorus_mg", "305"),
    ("potassium_mg", "306"),
    ("zinc_mg", "309"),
    ("copper_mg", "312"),
    ("selenium_ug", "317"),
    ("cholesterol_mg", "601"),
    ("caffeine_mg", "262"),
    ("alcohol_g", "221"),
]

# WWEIA categories that are not food for the person logging: baby foods,
# baby drinks, infant formula, human milk.
LEFT_OUT = {
    "9002", "9004", "9006", "9007", "9008", "9010", "9012",
    "9202", "9204", "9402", "9404", "9602",
}


def number(text: str) -> str:
    """A value to three significant figures, without trailing zeros."""
    value = float(text)
    if value == 0:
        return "0"
    out = f"{value:.3g}"
    if "e" in out:
        out = f"{value:.6f}".rstrip("0").rstrip(".")
    return out


def main() -> None:
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    folder, out_path = sys.argv[1], sys.argv[2]
    release = os.path.basename(os.path.normpath(folder))

    wanted = {nbr: key for key, nbr in COLUMNS}
    foods = {}
    with open(os.path.join(folder, "food.csv"), newline="") as f:
        for row in csv.DictReader(f):
            if row["food_category_id"] in LEFT_OUT:
                continue
            name = " ".join(row["description"].split())
            if "\t" in name or not name:
                continue
            foods[row["fdc_id"]] = (name, {})

    with open(os.path.join(folder, "food_nutrient.csv"), newline="") as f:
        for row in csv.DictReader(f):
            food = foods.get(row["fdc_id"])
            key = wanted.get(row["nutrient_id"])
            if food is not None and key is not None and row["amount"] != "":
                food[1][key] = number(row["amount"])

    keys = [key for key, _ in COLUMNS]
    with open(out_path, "w", newline="\n") as out:
        out.write(f"# USDA FNDDS via FoodData Central ({release}), public domain, per 100 g\n")
        out.write("\t".join(["fdc_id", "name", *keys]) + "\n")
        kept = 0
        for fdc_id, (name, values) in sorted(foods.items(), key=lambda kv: int(kv[0])):
            if any(key not in values for key in keys):
                print(f"skipped {fdc_id} {name!r}: a nutrient is missing", file=sys.stderr)
                continue
            out.write("\t".join([fdc_id, name, *(values[key] for key in keys)]) + "\n")
            kept += 1
    print(f"{kept} foods written to {out_path}", file=sys.stderr)


if __name__ == "__main__":
    main()
