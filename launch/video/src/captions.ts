// Every line the film writes on screen, in one place, so that the set can be
// read, and changed, as a set. A scene takes its line from here and never has
// one of its own. '\n' is where a line breaks when it needs two.
//
// Written with two other writers (Claude Fable and Gemini Neon, separately,
// then each over the other's) and checked against what is true of the app:
// `../../storyboard.md` says which claim each may make.
export const CAPTIONS = {
  // The roll call, on the computer.
  rollMail: 'Answer your mail.',
  rollCalendar: 'Plan your week.',
  rollLife: 'Track your health, your money, your screen time.',
  // The turn.
  turn1: 'Everything you do, in one place.',
  turn2: 'And one assistant, on every screen.',
  // The four screens: a set.
  monday: 'On your phone,\nit knows your journal.',
  browser: 'In your browser, it knows your week.',
  tablet: 'On your iPad, it knows the book.',
  keyboard: 'In any app, switch to\nJatayu’s keyboard.',
  // Wednesday morning, a workout.
  health1: 'It remembers every set and what’s next.',
  health2: 'Then it shows you where the work went.',
  // Thursday, on the computer.
  thursday1: 'You asked on Monday. It remembered.',
  thursday2: 'It suggests what’s next. You decide.',
  // Friday.
  friday: 'No message goes out without your yes.',
  // One home.
  home1: 'One computer stays on. Every screen opens it.',
  home2: 'Your computer, or a small server at home.',
  home3: 'Lock it once. Every screen locks.',
  // The close: the second line is in gold.
  close1: 'It knows you.',
  close2: 'You hold the key.',
  // Beside a phone or a tablet, for as long as it is on screen: not released yet.
  soonPhone: 'Phone app coming soon',
  soonTablet: 'iPad app coming soon',
  // The keyboard is filmed on an Android phone, and says so.
  soonAndroid: 'Android app coming soon',
} as const

/** What is asked and answered on screen, where it is part of a capture. */
export const ON_SCREEN = {
  browserAsk: 'Which of these can we make?',
  browserAnswer: 'Saturday at 10. Wednesday at 5:30 is bike practice with Vera.',
  tabletAsk: 'Remind me who Mortimer is.',
  keyboardFrom: 'Marta',
  keyboardMessage: 'Can I call you on Friday morning?',
  keyboardAnswer: 'Sure, I’m free all morning.',
} as const
