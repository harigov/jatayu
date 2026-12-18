#!/usr/bin/env python3
"""Build crates/jatayu-core/data/exercises.json from free-exercise-db.

free-exercise-db is a public-domain (Unlicense) catalogue of exercises:

    https://github.com/yuhonas/free-exercise-db
    https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/dist/exercises.json

Download its dist/exercises.json and run:

    python3 -I scripts/exercises.py <exercises.json> crates/jatayu-core/data/exercises.json

The output keeps the fields the app reads (no images), turns a null equipment
into "other", and marks the common staples of gym and home training so the
exercise picker can show them first. The file is compact: one exercise a line.
"""

import json
import os
import sys

# The staples of a gym and of home training, chosen by hand to cover every
# muscle group and every common implement.
COMMON = {
    "Barbell_Bench_Press_-_Medium_Grip",
    "Barbell_Incline_Bench_Press_-_Medium_Grip",
    "Decline_Barbell_Bench_Press",
    "Dumbbell_Bench_Press",
    "Incline_Dumbbell_Press",
    "Dumbbell_Flyes",
    "Cable_Crossover",
    "Pushups",
    "Push-Up_Wide",
    "Decline_Push-Up",
    "Dips_-_Chest_Version",
    "Dips_-_Triceps_Version",
    "Bench_Dips",
    "Barbell_Squat",
    "Front_Barbell_Squat",
    "Goblet_Squat",
    "Bodyweight_Squat",
    "Dumbbell_Squat",
    "Leg_Press",
    "Hack_Squat",
    "Dumbbell_Lunges",
    "Barbell_Lunge",
    "Barbell_Walking_Lunge",
    "Bodyweight_Walking_Lunge",
    "Leg_Extensions",
    "Lying_Leg_Curls",
    "Seated_Leg_Curl",
    "Romanian_Deadlift",
    "Barbell_Deadlift",
    "Sumo_Deadlift",
    "Trap_Bar_Deadlift",
    "Stiff-Legged_Barbell_Deadlift",
    "Good_Morning",
    "Barbell_Hip_Thrust",
    "Barbell_Glute_Bridge",
    "Single_Leg_Glute_Bridge",
    "Glute_Kickback",
    "Standing_Calf_Raises",
    "Seated_Calf_Raise",
    "Smith_Machine_Calf_Raise",
    "Donkey_Calf_Raises",
    "Calf_Press",
    "Bent_Over_Barbell_Row",
    "One-Arm_Dumbbell_Row",
    "T-Bar_Row_with_Handle",
    "Seated_Cable_Rows",
    "Wide-Grip_Lat_Pulldown",
    "Close-Grip_Front_Lat_Pulldown",
    "Pull_Through",
    "Face_Pull",
    "Pullups",
    "Chin-Up",
    "Inverted_Row",
    "Straight-Arm_Pulldown",
    "Band_Pull_Apart",
    "Barbell_Shoulder_Press",
    "Seated_Barbell_Military_Press",
    "Standing_Military_Press",
    "Dumbbell_Shoulder_Press",
    "Seated_Dumbbell_Press",
    "Arnold_Dumbbell_Press",
    "Push_Press",
    "Side_Lateral_Raise",
    "Front_Dumbbell_Raise",
    "Reverse_Flyes",
    "Cable_Rear_Delt_Fly",
    "Upright_Barbell_Row",
    "Barbell_Shrug",
    "Dumbbell_Shrug",
    "Barbell_Curl",
    "Dumbbell_Bicep_Curl",
    "Hammer_Curls",
    "EZ-Bar_Curl",
    "Preacher_Curl",
    "Cable_Hammer_Curls_-_Rope_Attachment",
    "Concentration_Curls",
    "Reverse_Barbell_Curl",
    "Triceps_Pushdown",
    "Triceps_Pushdown_-_Rope_Attachment",
    "EZ-Bar_Skullcrusher",
    "Lying_Triceps_Press",
    "Close-Grip_Barbell_Bench_Press",
    "Cable_Rope_Overhead_Triceps_Extension",
    "Tricep_Dumbbell_Kickback",
    "Handstand_Push-Ups",
    "One-Arm_Kettlebell_Swings",
    "Kettlebell_Thruster",
    "Kettlebell_Turkish_Get-Up_Lunge_style",
    "Crunches",
    "Sit-Up",
    "Plank",
    "Side_Bridge",
    "Hanging_Leg_Raise",
    "Flat_Bench_Lying_Leg_Raise",
    "Russian_Twist",
    "Cable_Crunch",
    "Ab_Crunch_Machine",
    "Ab_Roller",
    "Dead_Bug",
    "Flutter_Kicks",
    "Mountain_Climbers",
    "Rope_Crunch",
    "Tuck_Crunch",
    "Reverse_Crunch",
    "Air_Bike",
    "Hyperextensions_Back_Extensions",
    "Rack_Pulls",
    "Bent-Arm_Barbell_Pullover",
    "Straight-Arm_Dumbbell_Pullover",
    "Cable_Chest_Press",
    "Low_Cable_Crossover",
    "Machine_Bench_Press",
    "Leverage_Chest_Press",
    "Machine_Shoulder_Military_Press",
    "Smith_Machine_Squat",
    "Smith_Machine_Bench_Press",
    "Smith_Machine_Overhead_Shoulder_Press",
    "Childs_Pose",
    "Cat_Stretch",
    "Quad_Stretch",
    "Hamstring_Stretch",
    "Lying_Hamstring",
    "Seated_Hamstring",
    "Standing_Gastrocnemius_Calf_Stretch",
    "Calf_Stretch_Hands_Against_Wall",
    "Chest_And_Front_Of_Shoulder_Stretch",
    "Shoulder_Stretch",
    "Triceps_Stretch",
    "Side_Neck_Stretch",
    "Crossover_Reverse_Lunge",
    "Worlds_Greatest_Stretch",
    "Kneeling_Hip_Flexor",
    "Seated_Glute",
    "Lying_Glute",
    "Hamstring-SMR",
    "Quadriceps-SMR",
    "Piriformis-SMR",
    "Lower_Back-SMR",
    "Seated_Biceps",
    "Running_Treadmill",
    "Walking_Treadmill",
    "Jogging_Treadmill",
    "Bicycling",
    "Bicycling_Stationary",
    "Recumbent_Bike",
    "Elliptical_Trainer",
    "Rowing_Stationary",
    "Stairmaster",
    "Step_Mill",
    "Skating",
    "Jumping_Jacks",
    "Burpees",
    "Rope_Jumping",
    "Shadow_Boxing",
    "Swimming_Freestyle",
    "Rowing_On_Water",
    "Trail_Running_Walking",
    "Palms-Up_Barbell_Wrist_Curl_Over_A_Bench",
    "Cable_Wrist_Curl",
    "Farmers_Walk",
    "Plate_Pinch",
    "Isometric_Neck_Exercise_-_Front_And_Back",
    "Lying_Face_Down_Plate_Neck_Resistance",
    "Thigh_Adductor",
    "Thigh_Abductor",
    "Adductor_Groin",
    "Side_Lying_Groin_Stretch",
    "Monster_Walk",
    "Standing_Hip_Circles",
}


def main() -> None:
    if len(sys.argv) != 3:
        print("usage: python3 -I scripts/exercises.py <exercises.json> <out.json>", file=sys.stderr)
        sys.exit(2)
    src_path, out_path = sys.argv[1], sys.argv[2]
    with open(src_path, encoding="utf-8") as f:
        raw = json.load(f)

    known = {x["id"] for x in raw}
    missing = sorted(COMMON - known)
    if missing:
        print(f"common ids not in the data: {', '.join(missing)}", file=sys.stderr)
        sys.exit(1)

    kept = []
    for x in raw:
        kept.append(
            {
                "id": x["id"],
                "name": x["name"],
                "category": x["category"],
                "equipment": x.get("equipment") or "other",
                "level": x.get("level") or "",
                "mechanic": x.get("mechanic"),
                "force": x.get("force"),
                "primaryMuscles": x.get("primaryMuscles") or [],
                "secondaryMuscles": x.get("secondaryMuscles") or [],
                "instructions": x.get("instructions") or [],
                "common": x["id"] in COMMON,
            }
        )

    os.makedirs(os.path.dirname(out_path) or ".", exist_ok=True)
    lines = [
        json.dumps(item, ensure_ascii=False, separators=(",", ":")) for item in kept
    ]
    with open(out_path, "w", encoding="utf-8", newline="\n") as out:
        out.write("[\n")
        out.write(",\n".join(lines))
        out.write("\n]\n")
    print(f"{len(kept)} exercises written to {out_path}", file=sys.stderr)


if __name__ == "__main__":
    main()
