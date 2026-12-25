// The book of Tuesday's scene, as it is written. The mock has a short telling of
// The Hound of the Baskervilles in its own words; the page is held on screen for
// eight seconds, so Chapter II there opens with Conan Doyle's (1902, out of
// copyright), word for word and with nothing left out, from Project Gutenberg's
// text: https://www.gutenberg.org/ebooks/2852. (That text has "Chapter 2. The
// Curse of the Baskervilles"; the numeral here is Roman, as the mock heads every
// chapter and the roll call shows it.) The roll call reads the same book from
// the head of Chapter I: ROLL_BOOK_EDITS.
//
// `rewrite(context, 'mock-documents.ts', BOOK_EDITS)`, see media-stage.mjs.

/** From the head of the chapter to where Dr. Mortimer begins to read aloud. */
const SAID = [
  '“I have in my pocket a manuscript,” said Dr. James Mortimer.',
  '“I observed it as you entered the room,” said Holmes.',
  '“It is an old manuscript.”',
  '“Early eighteenth century, unless it is a forgery.”',
  '“How can you say that, sir?”',
  '“You have presented an inch or two of it to my examination all the time that you have been talking. It would be a poor expert who could not give the date of a document within a decade or so. You may possibly have read my little monograph upon the subject. I put that at 1730.”',
  '“The exact date is 1742.” Dr. Mortimer drew it from his breast-pocket. “This family paper was committed to my care by Sir Charles Baskerville, whose sudden and tragic death some three months ago created so much excitement in Devonshire. I may say that I was his personal friend as well as his medical attendant. He was a strong-minded man, sir, shrewd, practical, and as unimaginative as I am myself. Yet he took this document very seriously, and his mind was prepared for just such an end as did eventually overtake him.”',
  'Holmes stretched out his hand for the manuscript and flattened it upon his knee. “You will observe, Watson, the alternative use of the long *s* and the short. It is one of several indications which enabled me to fix the date.”',
  'I looked over his shoulder at the yellow paper and the faded script. At the head was written: “Baskerville Hall,” and below in large, scrawling figures: “1742.”',
  '“It appears to be a statement of some sort.”',
  '“Yes, it is a statement of a certain legend which runs in the Baskerville family.”',
  '“But I understand that it is something more modern and practical upon which you wish to consult me?”',
  '“Most modern. A most practical, pressing matter, which must be decided within twenty-four hours. But the manuscript is short and is intimately connected with the affair. With your permission I will read it to you.”',
  'Holmes leaned back in his chair, placed his finger-tips together, and closed his eyes, with an air of resignation. Dr. Mortimer turned the manuscript to the light and read in a high, cracking voice the following curious, old-world narrative:',
]

/** The manuscript, which the book sets in from the page: how it begins. Below
 *  the fold here, and as long as the telling it stands in for, so the reader
 *  still counts eight sections. */
const READ_OUT = [
  '“Of the origin of the Hound of the Baskervilles there have been many statements, yet as I come in a direct line from Hugo Baskerville, and as I had the story from my father, who also had it from his, I have set it down with all belief that it occurred even as is here set forth. And I would have you believe, my sons, that the same Justice which punishes sin may also most graciously forgive it, and that no ban is so heavy but that by prayer and repentance it may be removed. Learn then from this story not to fear the fruits of the past, but rather to be circumspect in the future, that those foul passions whereby our family has suffered so grievously may not again be loosed to our undoing.',
  '“Know then that in the time of the Great Rebellion (the history of which by the learned Lord Clarendon I most earnestly commend to your attention) this Manor of Baskerville was held by Hugo of that name, nor can it be gainsaid that he was a most wild, profane, and godless man. This, in truth, his neighbours might have pardoned, seeing that saints have never flourished in those parts, but there was in him a certain wanton and cruel humour which made his name a by-word through the West. It chanced that this Hugo came to love (if, indeed, so dark a passion may be known under so bright a name) the daughter of a yeoman who held lands near the Baskerville estate. But the young maiden, being discreet and of good repute, would ever avoid him, for she feared his evil name. So it came to pass that one Michaelmas this Hugo, with five or six of his idle and wicked companions, stole down upon the farm and carried off the maiden, her father and brothers being from home, as he well knew. When they had brought her to the Hall the maiden was placed in an upper chamber, while Hugo and his friends sat down to a long carouse, as was their nightly custom. Now, the poor lass upstairs was like to have her wits turned at the singing and shouting and terrible oaths which came up to her from below, for they say that the words used by Hugo Baskerville, when he was in wine, were such as might blast the man who said them. At last in the stress of her fear she did that which might have daunted the bravest or most active man, for by the aid of the growth of ivy which covered (and still covers) the south wall she came down from under the eaves, and so homeward across the moor, there being three leagues betwixt the Hall and her father’s farm.',
]

/** Chapter I as far as the roll call can scroll in it, and a little on. */
const BREAKFAST = [
  'Mr. Sherlock Holmes, who was usually very late in the mornings, save upon those not infrequent occasions when he was up all night, was seated at the breakfast table. I stood upon the hearth-rug and picked up the stick which our visitor had left behind him the night before. It was a fine, thick piece of wood, bulbous-headed, of the sort which is known as a “Penang lawyer.” Just under the head was a broad silver band nearly an inch across. “To James Mortimer, M.R.C.S., from his friends of the C.C.H.,” was engraved upon it, with the date “1884.” It was just such a stick as the old-fashioned family practitioner used to carry—dignified, solid, and reassuring.',
  '“Well, Watson, what do you make of it?”',
  'Holmes was sitting with his back to me, and I had given him no sign of my occupation.',
  '“How did you know what I was doing? I believe you have eyes in the back of your head.”',
  '“I have, at least, a well-polished, silver-plated coffee-pot in front of me,” said he. “But, tell me, Watson, what do you make of our visitor’s stick? Since we have been so unfortunate as to miss him and have no notion of his errand, this accidental souvenir becomes of importance. Let me hear you reconstruct the man by an examination of it.”',
  '“I think,” said I, following as far as I could the methods of my companion, “that Dr. Mortimer is a successful, elderly medical man, well-esteemed since those who know him give him this mark of their appreciation.”',
  '“Good!” said Holmes. “Excellent!”',
  '“I think also that the probability is in favour of his being a country practitioner who does a great deal of his visiting on foot.”',
  '“Why so?”',
  '“Because this stick, though originally a very handsome one has been so knocked about that I can hardly imagine a town practitioner carrying it. The thick-iron ferrule is worn down, so it is evident that he has done a great amount of walking with it.”',
  '“Perfectly sound!” said Holmes.',
  '“And then again, there is the ‘friends of the C.C.H.’ I should guess that to be the Something Hunt, the local hunt to whose members he has possibly given some surgical assistance, and which has made him a small presentation in return.”',
  '“Really, Watson, you excel yourself,” said Holmes, pushing back his chair and lighting a cigarette. “I am bound to say that in all the accounts which you have been so good as to give of my own small achievements you have habitually underrated your own abilities. It may be that you are not yourself luminous, but you are a conductor of light. Some people without possessing genius have a remarkable power of stimulating it. I confess, my dear fellow, that I am very much in your debt.”',
]

/** A chapter's text, under its own head, in place of the mock's. */
const chapter = (title, key, blocks) => [
  new RegExp(`(h\\(1, "${title.replaceAll('.', '\\.')}", "${key}"\\),)[\\s\\S]*?(\\n\\s*\\],)`),
  `$1${blocks.join(', ')}$2`,
]
const said = (t) => `p(${JSON.stringify(t)})`
const readOut = (t) => `q(${JSON.stringify(t)})`

export const BOOK_EDITS = [chapter('Chapter II. The Curse of the Baskervilles', 'ch2', [...SAID.map(said), ...READ_OUT.map(readOut)])]

/** The roll call's: Chapter I too, and one section less of Chapter II, which is
 *  out of sight there, so that the reader says "of 8" in both scenes. */
export const ROLL_BOOK_EDITS = [
  chapter('Chapter I. Mr. Sherlock Holmes', 'ch1', BREAKFAST.map(said)),
  chapter('Chapter II. The Curse of the Baskervilles', 'ch2', SAID.map(said)),
]
