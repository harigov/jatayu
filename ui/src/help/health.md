---
title: Health
about: Sleep, workouts, meals, medications and lab results on one page.
group: Apps
app: health
settings: health
order: 12
related: sessions, goals, privacy, files, assistant
words: log a workout, apple health, health connect, fitness, steps, apple watch, warm up, stretch, kg, lb, pounds, glucose, diabetes, cgm, libre, calories, food diary, pills, meds, prescriptions, blood test, mood, weight
---

Health puts what your watch and phone measure beside what you take, eat and feel, and the papers from your doctors. Open it from the app bar. If it isn’t there, turn it on in [Settings → General](settings:general).

It is not a medical device. It shows your own numbers against targets you set, and it can be wrong. Ask your doctor before you act on them, and keep a glucose sensor’s own alarms on.

## Getting your data in

Most of this starts in [Settings → Health](settings:health), under **Sources**.

- **From your phone:** in the Jatayu phone app, choose **Connect Apple Health** or **Connect Health Connect**. It sends the last thirty days, then what’s new while you use the app. An iPhone can also send in the background, and it fills in your date of birth, sex and height if you left them empty. What you later delete on the phone stays in Jatayu.
- **Your iPhone history:** in Apple’s Health app, tap your picture, then **Export All Health Data**. Back here, press **Choose export.zip…**. Importing twice adds nothing twice.
- **A FreeStyle Libre sensor:** choose **Connect FreeStyle Libre** and sign in to LibreLinkUp. It only holds about twelve hours, so bring older readings in with **Import a LibreView export**. A phone that keeps its own vault fetches them only when Jatayu runs, so a gap over twelve hours loses readings.
- **By hand:** in Health, open **Vitals** and choose **Add a reading** (or, on **Overview**, **Add**, then **Add a reading**) for weight, blood pressure, glucose, measurements and the like.

When two devices count the same steps, only one counts. Change which under **Preferred device**. Pausing a source stops new data, and deleting it keeps what it brought.

## Reading the Overview

**Overview** shows today: last night’s sleep, activity, food, mood, doses due and trends. **Readiness** is a score out of 100 that compares today with your own last 30 days. It needs about a week of heart and sleep data. Readiness, the sleep score and muscle recovery are Jatayu’s own rough guides, not medical measures.

The other pages are in the sidebar. On Overview and the pages with charts, the left and right arrow keys go back and forward in time, and **T** returns to today. On a phone, swipe left or right to do the same. Put a finger on a chart to read each value, and drag the body to turn it.

## Workouts and your body

In **Training**, press **Start workout**, add exercises and log each set. Finishing shows your volume and personal bests. Right-click a set, or press and hold it, to mark it as a warm-up, which stays out of both, or to delete it.

What you lift can be in kg or lb, whatever your body weight is in. Press the unit beside a weight in a session.

To follow a workout set by set, with rests timed and the next weight worked out, press **Start** under **Saved workouts**. That opens a [session](help:sessions), which is logged when you finish it. The pencil beside a saved workout changes it.

An iPhone saves the workouts and stretches you do in Jatayu to Apple Health. It asks before the first one, even if you connected Apple Health before: reading and saving are allowed separately. If it never asked, open [Settings → Health](settings:health) on the iPhone and press **Allow saving…** under **Sources**.

Workouts you did on your computer, or before you allowed it, are saved when you next open Jatayu on the iPhone, if they are from the last ten days and you checked off the sets as you went. It can take up to two hours after your last set. If your Apple Watch or another app recorded the same workout, that one is kept. Turn this off with **Save workouts to Apple Health** under **Sources**. Workouts you do while it is off are not saved later. If you pair the iPhone again or connect it to a different vault, only the workouts you do on the iPhone are saved. To include the computer’s again, turn this off and on, or connect Apple Health again.

On the body card, **Add photos** opens a body check-in. Your AI provider estimates body fat and sizes from the photos, and you correct them before saving. **Enter it myself** skips the estimate. **Add a scan report** reads a DEXA or similar report. A body fat carried on from an earlier check-in keeps that day, so a newer scale reading or scan counts ahead of it.

## Logging meals and mood

Choose **Log a meal**: on the **Eaten today** card here or on [Home](help:home), under **Add** on **Overview**, under **Log** on Home, in **Nutrition**, or by typing it in the bar at the top from anywhere.

1. Under **What did you eat?**, type it, such as “tandoori pizza, 2 slices”, or add a photo: **Take a photo** or **Choose a photo** on a phone; on a computer, paste, drop or **Add a photo**. A meal under **Usual and recent** takes one press, with **Undo**. Beside a photo, typing still finds your own foods and the food search.
2. Check the foods. Change an amount with **−** and **+**, pick another food where Jatayu isn’t sure, or say what’s wrong under **Fix or add anything…**. **Add a food** offers your past meals too, and pressing one adds its foods to the list. You can add a photo here as well, then choose **Add the foods in it** if you want them on the list.
3. Press **Save**. You can save at any step, without waiting.

A meal saved with no foods yet is left out of the day’s totals until you choose **Fill in the foods** in **Nutrition**. For packaged food, choose **Look up a barcode** and type the number under it. Meal, day and time are guessed; press that line to change them. Open a logged meal to change or delete it.

With no AI set up, you search for foods, or save your words and add the calories later. If no model you chose can look at photos, the photo is kept and the estimate is made from your words, so say what you ate.

In **Mind**, log a mood, meditation or an ache. Two short questionnaires for depression and anxiety are off until you turn them on.

## Medications and conditions

Add each medication under **Medications** with its times. Jatayu reminds you, and you press **Taken** or **Skip**, or on a phone swipe the dose right or left. A browser is reminded by notification only, so the computer with your vault must be on. A connected phone can keep reminders of its own, which begin “If you haven’t taken it yet”: a dose logged on your computer may still ring until you next open Jatayu on the phone. Timing rules you add, such as an empty stomach, are checked afterwards and shown as notes. To keep a medication’s history, set it to **Stopped** instead of deleting it.

A change to a medication’s times, or pausing it, counts from that day on: earlier days are judged by what was true then, so a week paused isn’t a week missed. A dose you took stays taken when you travel to another time zone.

**Conditions** can start from a plan for type 1 diabetes, type 2 diabetes or an underactive thyroid. You review its targets and tests before anything is added. **Prepare for a visit**, on a condition, writes a page for your next appointment. Read it before you share it. **Print** opens the print dialog; on a phone it makes a PDF to share or print.

## Adding lab reports

Under **Records**, add a PDF or picture, then choose **Read results**. Nothing is saved until you check each value against the page and press **Save results**. These documents are always encrypted, even though other [files](help:files) may not be.

## What Jatayu does here

Jatayu answers questions about your health data. It logs what you tell it, such as a meal, dose, reading, lab result, workout sets or mood, without asking first. It can’t change your medications or conditions.

What you type or photograph to log a meal goes to your AI provider to be estimated, and the sheet names it. A model that runs on this computer keeps the photo here. Photos of labels and your body, and your documents, go to your AI provider only when you ask for them to be read. So does the data behind a visit summary, and what Jatayu reads to answer you. [What leaves your computer](help:privacy) has the list.

## Questions

**Why is there no Readiness score?**
It needs about a week of history, including heart rate variability or resting heart rate and one other measure.

**Why is data from my phone missing?**
Open the app on the phone so it can send. Then look at **What it may read** in the phone’s [Settings → Health](settings:health). An iPhone never tells Jatayu what it was refused.

**Why is my Apple Watch not recording?**
Jatayu has no Watch app, so it records on the iPhone. When you also start a workout on the Watch, the Watch’s is kept.

**Why are my steps lower than the total of my devices?**
Overlapping steps are counted once, from the preferred device.

**Which units does Health use?**
The ones usual where you are, going by your time zone, until you choose. Under **Units & food** in [Settings → Health](settings:health), pick US, Metric or My own mix. Blood glucose has its own choice.

**Can I see glucose in mmol/L?**
Yes, under **Units & food** in [Settings → Health](settings:health). Only the display changes.
