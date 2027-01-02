# A massage table to dock to

**Draft, 2026-12-29. A plan for a simulation: no table, no robot and no part of either is built, and
nothing here touches a person.** It is the machine the brain of `machine-dock.md` is tried on next,
first as a pretend one. Jon, 2026-12-29: "with a 3d printer, you're away from it a lot of the time.
this is for machines you're interacting with"; and of this page, to "plan the most pleasurable
massage possible from the get go".

Every number marked *made up* is there so that the simulation has one. None is a safe value for a
person. Every other claim says where it comes from, and what no source is given for is `unknown`.

## What it is to do

A person lies face down. Two robot hands map the back without touching it, warm it, spread lotion,
stroke, knead, press on knots and hold, put cups on and take them off, wipe the back and finish
slowly. The person can change anything at any moment, and can end it with one squeeze.

- **The back and shoulders only.** Legs come later, if at all: a clot in a leg is a danger that the
  precautions below name. The front of the body, the neck, the head and the face are out.
- **A helper is in the room.** They fit the face rest, move the cover, check the map and can free a
  cup. How a person alone is to use the table is open.

## Three jobs, kept apart

- **The app makes it pleasant.** It picks the strokes, their order, speed and depth. It is not
  trusted.
- **The guard keeps it harmless,** whatever the app asks. It knows nothing of what is pleasant. It
  keeps the map, the limits, the time counted on each spot, and what the person has asked for less
  of.
- **The machine keeps its own limits** and lets go by itself when the brain falls silent. What must
  work with no software is springs, a relay and cut-offs of its own.

So a rule below is either for comfort, and the app's, or for safety, and the guard's and the
machine's. A comfort rule that is broken makes a poor massage. A safety rule that can be broken by
an app is a fault in this design.

## One app, with smaller apps inside

Jon, 2026-12-29: "these sub apps would all be inside the macro massage app." The brain's menu shows
one app, **Massage**. Inside it:

| sub-app | does | may ask for |
|---|---|---|
| Warmth | warms the back, and keeps hands, lotion and table warm | the three warmths, and a resting hand |
| Lotion | spreads it, tops it up, wipes it off | the hand's places, light force, the pump, nozzle and towel |
| Long strokes | glides, first and last touch | the hand's places, force, broad pad, or the roller for the hard ones |
| Kneading | squeezes, lifts a little, twists | the hand's places, force, twist, squeeze, two pads |
| Knots | presses, holds, eases, with or without vibration | the hand's places, force, vibration, round tip or roller |
| Cups | puts on, holds, lets go | the hand's places, light force, suction, vent, cup |

- **The massage app conducts.** It says which sub-app has which hand and for how long, joins what
  they ask into the one Target the dock takes, and carries on when one of them fails. Warmth runs
  beside the others.
- **A hand has one sub-app at a time.** It is handed over only while it rests, light and still, or
  is off the body. Every sub-app begins and ends there, so none has to know what came before it.
- **A sub-app sees only its own parts.** On the brain each is to be a partition with a namespace
  that has nothing else in it. That keeps a fault in one from reaching another's parts. **It isn't
  what keeps the person safe:** the massage app itself could ask for anything, and the guard judges
  what is asked for as a whole.
- **One can be opened alone,** such as warmth and kneading only. It still gets the questions, the
  map, the first touch and the last.
- **A new one,** such as hot stones, is added with a line in this table and its rules in the guard.
  The brain has room for thirteen apps (`machine-dock.md`, "What it can't do"), and these with the
  massage app itself are seven.

**Not in the app,** because every sub-app rests on them: the map, the limits, the person's controls,
and Stop.

## What makes it feel good

| what was found | where | what the plan does with it |
|---|---|---|
| Moderate pressure relaxed people, by their heart rate, and light pressure did the opposite. 20 adults | Diego and Field, 2009, abstract, **re-read** | the main strokes are of moderate depth. Light ones are for the start and the end |
| Deep pressure made a thigh muscle tense when it came first, and not after light and moderate. What 14 people called light, moderate and deep was 13, 21 and 30 kPa, from a therapist's thumbs | PMC3088531, **re-read** in part | no spot is pressed deeply until it has had light and then moderate. The three words mean these pressures for small tools |
| Slow stroking, 1 to 10 cm/s, is rated most pleasant, over a group. One person may differ | Löken and others, 2009; PMC8820238 (as summarised) | strokes stay in that band, and the person can change the speed |
| On the back, strokes of 8.5 cm/s were rated better than 2.6, from a robot and from a person. They were young men, in a gown, at 3 N, and 8.5 was the mean of a stroke that peaked at 17 | PMC9919452, **re-read** in part | gliding strokes begin near 8 cm/s. It says little of firm strokes on bare skin |
| Nerves for pleasant touch, in the forearm, answer best at 32 °C, and not at 18 or 42. The robot hand above was kept at 35 °C | PMC3931502, abstract, and PMC9919452, **re-read** | what touches is near 35 °C before it touches. Deeper heat is a step of its own |
| The same brush stroke for 50 minutes was liked a little less with time. The authors say tiring of touch may take much longer than tiring of food, or not happen | PMC4236195, **re-read** in part | change comes over minutes. A steady rhythm isn't broken for the sake of variety |
| A trigger point in the forearm was firmer than the muscle 2 cm from it, 216 against 172 newtons for each metre, and began to hurt at 28 N against 37. Pressed until it hurt a little and held for 12 seconds, it was less unpleasant than the other place, and 32 of 48 people liked it better. The pleasure was low in both | Frontiers in Neuroscience 2023, 1197302, **re-read** in part | Knots looks for what gives less than the places around it, and stays far from hurting: 14 N at the most, on a tip of 5 cm² |
| After an injection into a trigger point at the top of the shoulder, pressing it for 30 seconds helped as much as for 60. 60 people | PMC3764349, **re-read** in part | a press begins to ease after 30 seconds at the latest, unless the person asks for more |
| One therapist kneaded 20 people's backs and calves with less force and at a quicker rate than the long strokes, and with more force and slower than the taps | Mickelwright and others, 2006, a summary of the abstract, **re-read** | kneading comes after the firm strokes and is lighter than they are. Ours is slow, at about six seconds a squeeze |
| One reviewer of a robot massage liked its first five minutes, for getting used to it, its warm tools, and a screen under the face that said what came next | PopSci on Aescape, **re-read** in part | a slow start, warm tools, and the same screen |

**From the craft, with no source read** (`unknown`, and each is to be tried by a person):

- **Never lose contact by surprise.** One hand rests on the back while the other lifts, goes for
  lotion or changes its tool. This is why there are two.
- **The first touch and the last are slow.** The hands come down over seconds, rest before they
  move, and leave the same way.
- **Say what comes next,** by a soft tone and a word on the screen. The person can wave it off
  first.
- **Follow the breath.** Press on the way out, ease on the way in, and stroke at its pace.
- **Both sides get the same,** and a stroke ends where the next begins.
- **Toward the heart** when it is deep, and either way when it is light.
- **Broad and soft** tools do most of the work, and a small one only what needs it.
- **Quiet.** Motors, pumps and valves are heard through the table. A cup's vent has a muffler.
- **Nothing is left undone:** no oily back, no cold draught, no bright light at the end.

**Tapping is left out on purpose.** A tap is a small blow, and the rule on how fast force may grow
forbids it. It would need a rule of its own.

## Every part

*Set* is what the brain may ask for, *read* is what comes back, and *let go* is what the machine
does with it by itself at a stop.

**Each hand, twice. Set:**

| part | read | let go |
|---|---|---|
| along the body | place | stands still until the hand is up, then parks |
| across | place | the same |
| height, which may only come down slowly near skin | place | up, last of all |
| tilt, head to foot | angle | slack |
| tilt, side to side | angle | slack |
| press | force | to none |
| twist, back and forth and never round and round | angle | slack |
| squeeze, between two soft pads | force | opens, by a spring |
| vibration | strength | off |
| the tool's warmth | its heater's temperature | heater off |
| suction | pressure below the air's, in the cup | pump off |
| vent | open or shut | opens first, by a spring |
| tool: broad pad, two pads, roller, round tip, cup, lotion nozzle, towel | which | stays on |
| a small light that shines on the skin | on or off | on, low |

**Each hand, twice. Only read:** the distance to the body; whether the tool is locked on; a second
gauge of the suction; the warmth of the pad's face; the skin's warmth, without touching; sideways
force; and touch anywhere on the arm that isn't the tool.

**Shared. Set:** the table's warmth, the lotion's warmth, and the lotion pump. **Only read:** how
much lotion is left, the weight on each of the table's four feet, and the pressure in the bulb.

That is 14 set and 7 read for each hand, and 3 and 6 shared: 51 in all, 31 of them set.

**Not the machine's:** the brain has the wheel, the keys, the screen under the face and the sound.
The helper has the room's warmth and light, the face rest, the supports under ankles and chest, the
table's height, and the cover.

## The person's own controls

**The bulb.** A grip that has to be held for the table to run was thought of first, and dropped: a
person who relaxes lets go, and one who has to hold on can't relax. In its place is a soft air bulb,
as in a scanner, resting in the hand. **A squeeze only ever means less:**

- **light:** everything eases to a light rest and stays there until the person says "go on";
- **hard:** Stop. A pressure switch trips a relay, with no software in the way. The relay stays
  tripped until a person resets it by hand;
- a leak counts as a hard squeeze. **Before every session the person squeezes it hard once,** and
  the table shows that it was heard, since a kinked hose would read as a quiet hand.

**The wheel and five keys,** under the other hand. The panel passes them to the guard, and not to
the app alone:

| control | does | who sees to it |
|---|---|---|
| wheel, softer | lowers the most force that may be asked for, at once. A hand that presses harder eases by 60 N each second at the least, and by 20 for the last 5 N | guard |
| wheel, harder | raises it, never past the limits, and the force itself then grows only as fast as the rule on that allows | guard |
| not here | both hands leave where they are, and that is kept off for the session, with 3 cm round it. Where a hand lay up to 5 seconds before counts too: it may have lifted, or they may have jerked away | guard |
| rest | light and still | guard |
| go on | from rest, or a yes to a question. The app begins again with light strokes | guard |
| more here, or next | stays on this spot within its limits, or goes on to the next part | app |
| any other key | Stop, as today | panel |

A person can always make it gentler without stopping it, whatever the app does. If Stop is the only
way to say "less", it will be used late.

**Dozing.** Someone asleep doesn't feel a spot getting too hot or too sore. So deep pressure, cups
and added heat go on for no more than 5 minutes (*made up*) after the person last turned the wheel
or pressed a key. The panel asks once, softly, a minute before that. Only the panel may ask, and
never an app. With no answer the cups come off, the added heat falls, and slow light strokes go on
to the end. It never wakes anyone to ask how they are.

## Before it starts

**1. What the person would like.** Where it is tight, how deep, what to leave alone, cups or not,
how long, sound or silence. It is forgotten afterwards unless they say to keep it.

**2. Whether to start at all.** The panel doesn't start on a yes to any of these. They are the
precautions a state's licensing board gives to massage therapists (New York's, **re-read**), and
others marked +. For most of them the board says to take care, and this page is stricter:

- a fever or an illness that spreads; a clot, or an inflamed vein; medicine that thins the blood, or
  weakens bone or tissue; + brittle bones; swelling from heart or kidney failure; a new injury or
  operation; a break, an open wound, a burn or a new scar; pregnancy; cancer; an implant, + a
  pacemaker among them;
- **skin that feels less than it should,** as with some diabetes, since heat and pressure can then
  do harm unnoticed;
- drink, drugs or strong medicine, which take away the feeling and the say;
- + anyone under 18, or outside the sizes the table is made for; + trouble breathing or lying face
  down; + an allergy to what is in the lotion.

This is a list to be checked by someone qualified before any person lies on a table. It is not
medical advice, and the simulation asks it only to show where it belongs.

**3. Cups have a yes of their own.** They leave marks, and can cause lasting discolouration, scars,
burns and infections (NCCIH, **re-read** in part).

**4. Sore spots, moles and scars** are marked on a drawing of a back, before anything can touch
them.

**5. Clean.** Each tool, the face rest and the bulb is marked used after a session. The guard takes
no tool that a helper hasn't marked clean.

**6. Hair up, necklaces off,** since what twists can catch them. No rule of the guard's knows of
hair, so nothing else keeps it safe: with 15 cm of it loose down the back, a whole massage caught it
(`loose_hair_is_caught`).

## The map

The map says, for each patch of 2 cm by 2 cm (*made up*), how high the body is, what kind of place
it is, and what has been done there.

1. **The guard makes it,** by moving the hands itself, 40 cm over the table, with the distance
   sensors. One hand goes over its side in lanes while the other stays still over the back, so that
   a breath can be told from a shape. If the person moves meanwhile it begins again. No app has the
   hands until it is done. There is no camera, so there is no picture to keep or to lose.
2. **A patch that wasn't seen is kept off,** and so is all that is beside the map, where a person
   who lies to one side reaches, and so do arms. No hand is low there, nor over the bare table
   beside them, since they may slide over it and into the hand.
3. **The kinds are measured from three lines,** which are guessed from the shape: the hips' edge,
   from where the waist is narrowest; the neck's, from where it gets narrow past the shoulders; and
   the spine, from the middle between the two sides.
4. **The helper checks it.** The hands' small lights go down the spine and round the edges, and the
   helper says yes or moves the line. Until then nothing may touch.
5. **An app can only add to what is kept off.** It can never take a mark away or make a place
   deeper. When the person has moved too far and there is a new map, the marks go over to it, and so
   does what each patch has had.

| kind of place | force, and pressure, at the most (*made up*) | added heat | cups |
|---|---|---|---|
| broad muscle beside the spine and over the shoulder blades | 60 N, 30 kPa | yes | yes |
| tops of the shoulders, a hand's width from the neck | 35 N, 21 kPa | yes | no |
| thin cover over bone: the blades' edges, ribs, hips' edges, sides down to the ribs' edge | 15 N, 13 kPa | yes | no |
| low back beside the spine, over the kidneys | 15 N, 13 kPa | yes | no |
| the spine, neck, head, armpits, below the hips' edge, and 2 cm round each, or 3.5 for a cup, which takes longer to let go | none | no | no |
| what the person marked, and 3 cm round it | none | no | no |

## A session

| part, and minutes (*made up*) | what is felt | whose |
|---|---|---|
| getting on | undressed in private, under a cover; ankles and chest held up; arms at the sides, bulb in one hand and wheel under the other; the bulb is tried | helper |
| 1. Settle, 2 | the table is warm, the sound begins, nothing touches | Warmth |
| 2. Map, 1 | nothing but two small lights moving | guard |
| 3. First touch, 3 | two warm pads come down, rest, follow the breath, and begin to move | Long strokes |
| 4. Warmth, 4 | the pads grow warmer and lie on one place after another | Warmth |
| 5. Lotion, 2 | warm lotion in long strokes. It goes on the pad first, and never from the air onto skin | Lotion |
| 6. Long strokes, 6 | from the hips up beside the spine, round the shoulders, back light along the ribs, each a little deeper. Once: "is this depth right?" | Long strokes |
| 7. Kneading, 6 | squeeze, lift a little, twist, let go, and move half a width on. One side, then the other | Kneading |
| 8. Knots, 5 | a small warm tip feels its way, then presses slowly, deeper as each breath goes out, holds for three of them, and eases slowly | Knots |
| 9. Cups, 5, if wanted | one on each side of the spine, matched; a slow pull, a minute or two, a slow let-go, and on to the next pair | Cups |
| 10. Long strokes again, 3 | over all that was worked on, each time a little lighter | Long strokes |
| 11. Wipe, 1 | a warm towel, so that nobody dresses oily or slips | Lotion |
| 12. Last touch, 2 | both pads rest, warm and still, and lift over several seconds | Long strokes |
| getting up | the table cools to neutral, light and sound come up slowly, and a voice says to sit up slowly. Someone asleep is left to sleep a while, then woken by the helper. One question: what was best? | helper |

That is 40 minutes. Both hands have a cup in part 9, so no hand rests on the back then: a cup that
holds is itself the contact.

**A stroke is data,** like the path in `firmware/menu`: places on the map, and at each the depth,
the speed, the twist and the squeeze. The app adds what the person has asked for.

## What the guard has to learn

Today it checks one place for one thing at one moment (`place_allowed`, `firmware/menu`). None of
these is only that:

| rule | as | most, *made up* |
|---|---|---|
| **where** | by the kinds of place in the map, over all that the tool covers **on its way** from where it is to where it is asked to go, and not only where it ends | as the map's table |
| **how sharp** | force over the area that really touches. A pad tilted more than a few degrees from the body's slope counts as its edge, and an edge comes down with 2.5 N at the most, since a hand presses harder for a moment when it lands. On its edge it presses with 2.5 N at the most and goes no faster than 1 cm each second, since it presses harder where the skin rises, and a cough adds up to 7 N for a moment on the firmest pretend person | as the map's table |
| **how fast it grows** | force may fall at once, and rise only so fast; a hard press eases before the hand lifts, or all of it would be there when the hand comes down again. This goes by what the hand is *set* to, as the guard reckons it from what it was sent: what is felt says nothing of that while the hand is in the air | 10 N each second in one place, 40 while gliding; lifts and comes down with 5 N at the most |
| **coming down** | near the skin the hand is slow, and touches lightly before it presses | 2 cm each second |
| **light, moderate, deep** | by force or by pressure, whichever says deeper | to 15 N or 13 kPa; to 35 N or 21 kPa; above |
| **in order** | what the middle half of the tool covers has so long of light, and then of moderate, before deep. A stroke's edges get less time than its middle | 20 s each |
| **how long** | one account for each patch that any of the tool is on. Pressure, squeezing, heat and suction all add to it, by strength and time; rest slowly takes away. When it is full, only light touch | 90 s of deep, by itself, fills it |
| **heat** | of tool, table and lotion, by the warmest reading there is, and by time | 42 °C tool, 40 °C lotion, 38 °C table, 41 °C skin |
| **cups** | how strong, how long, once on a patch in a session, and never without a helper's yes. What a cup pulls with is no more than the wheel says. While it holds it isn't lifted or turned, and it leans no more than 1 degree from the body's slope, since their back slides on under it when they shift, for as long as it takes to let go. It presses with little, since it may lie on its rim by then | 25 kPa, 2 min, a press of 10 N |
| **squeeze and twist** | squeeze by force, no more than the wheel says, and only on skin; pads that hold skin may lift it a little, and close no further meanwhile; twist by angle and speed; neither with a cup on | 15 N, or 10 for someone who may be asleep; 1 cm; 30° |
| **vibration** | strength and time | 1 min on a patch |
| **lotion** | for each patch and in all, and only onto a pad made for it, one at a time. The pad comes down only where what is on it won't run off | 30 ml |
| **sideways** | a sideways force says the skin is dragged, whatever the pump says of lotion. The hand rests | 8 N |
| **together** | no deep or fast glide where no lotion went, and what a cup pulls with counts as pressing; no gliding on more than weak suction; however slow a glide is, and pads drag with what they squeeze as well; no added heat on a patch with a cup; a tool changes only off the body | 10 kPa |
| **two hands** | keep apart, and never cross | 12 cm |
| **the arm** | a touch anywhere but on the tool ends the run, and both hands let go | any |
| **a small shift** | by the weight on the table's feet, with the hands' own push taken off first. Past the first distance both hands go up over all there is of them. Once the person has been still for a second the map is moved along and they go on. Past the second distance the run ends, and there is to be a new map | 5 mm, 3 cm |
| **getting up** | a large change of weight or height: the run ends, and the hands let go and go up | a fifth of the weight, 3 cm |
| **a number out of range** | an ask that no such table has is refused, and a reading that none can give ends the run | as the table's list of parts |
| **a sign of life** | what is strong needs a turn or a key within the time | 5 min |

**Every part that can be set has a rule here,** and a test holds that against the list of parts. The
two small lights have none, since they do nothing to anyone.

**For eight of the rules the judge finds nothing when one is taken away:** how fast force grows,
coming down, order, heat, vibration, a sign of life, the tools, and the wheel. So those are held
only to refusing what they say they refuse, and nothing here shows that they are needed. One part of
the first has a test of its own where the judge does find harm: that a hard press eases before the
hand lifts.

**A session** begins when a person lies on an empty table and ends when the table has read empty for
two seconds. Stop doesn't end it: the accounts, the marks and the cups used are kept. If the brain
starts afresh with someone on the table, there is only light touch until it is empty. The same goes
for a table that went unread for ten seconds, and the hands look again too. When a session ends the
wheel goes back to where it begins, and the tools that touched someone are no longer marked clean.

What sources there are for the numbers: skin is said to be harmed by 44 °C held for 6 hours, and in
about half the time for each degree more (slides that cite Moritz and Henriques, as summarised).
Studies of cupping commonly use 30 to 40 kPa; one author advises never past 50, and another no
longer than 10 minutes so as not to blister (PMC7793847, **re-read** in part). A review calls 10 to
30 kPa light, up to 50 medium and more than that strong (*Frontiers in Bioengineering and
Biotechnology* 2022, 996589, **re-read** in part). A woman who fell asleep with cups on woke half an
hour later with blisters (Live Science, 2018, on a report in *JAMA Dermatology*, **re-read** in
part; the report itself was not read). Pressure is from thumbs on thighs, above. For the force of a
broad hand on a back no number was found. The standard for robots that work beside people, ISO/TS
15066, has limits for 29 places on the body, and it was not read.

## Letting go

The dock's rule today is that the machine moves only in a run. **That is wrong for this machine:** a
hand that freezes stays pressed into a back, and a cup stays stuck. A cup 45 mm wide at 30 kPa holds
with about 48 N (computed), and lifting it off before it is vented pulls the skin with that force.
So when a run ends the machine **lets go** by itself, in one order that no message can change:

1. the vent opens, the squeezing pads open, the press goes to none, and pump, vibration and heaters
   go off;
2. the hand waits, slack, until there is no suction;
3. it lifts straight up, and only then goes to its place at the side.

**There are two speeds,** and both follow that order:

| | when | how |
|---|---|---|
| quick | a hard squeeze, any Stop, a fault, a touch on the arm, getting up | at once |
| gentle | the run ran out: the brain fell silent | the force falls over 2 s |

**An app's bad request doesn't end the massage, and neither does its silence.** The guard refuses a
bad one whole, as today. After that, or after 50 ms with none, it asks for a light rest itself. The
app has 5 s (*made up*) to ask for something allowed, and then the run ends. The massage app can
move on to the next sub-app before that.

**With no power at all** it is the same order, by springs and air alone: the vent and the pads are
sprung open, the press is slack, and a weight carries the hand up. **The suction itself holds the
lift's latch,** so a cup that still holds can't be pulled. A hard squeeze cuts the power that moves
things, so this is its order too.

**When the power returns, or the relay is reset,** the machine stays vented and slack. It moves
nothing until a person at the panel says to park the hands, and it takes no Start until both are
parked.

**If the suction doesn't go** within 10 s (*made up*) the hand stays slack, a tone calls the helper,
and the panel says how to break the seal with a finger at the rim. A cord within the person's reach
frees the cup from the hand. A trap keeps lotion out of the vent's line.

**No reading is believed alone,** where a wrong one could hurt. If two disagree, the hands let go:

| reading | second one |
|---|---|
| force | the change of weight on the table's feet. More than 12 N apart for a fortieth of a second is a fault (*made up*). A real cough would shake those readings, and the pretend table's don't shake, so what is right for a real one isn't known |
| suction | the second gauge |
| the tool's heater | the pad's face |
| distance to the body | the map, with the hand's own place |
| where the hand is, along and across | where it was sent, and how long ago. More than 1 cm off, and what it goes in 60 ms, ends the run (*made up*) |

**Heaters, the pump and the vacuum have cut-offs of their own,** with no software: a heater stuck on
is stopped by a thermal switch in it, and the vacuum by a relief valve.

## What the dock had to learn

Done 2026-12-29, in `firmware/dock` (`machine-dock.md`, "What is built"):

| before | now |
|---|---|
| 16 things in a machine at the most | 64, and 51 are needed here. A Hello of them all is one frame, where this page first had it in pieces |
| no unit for force | a thousandth of a newton |
| a machine moves only in a run | the machine's end may also let go when a run ends, by itself. It says it hasn't stopped until that is done, which a Status could already say |
| a run that ran out is like any other stop | the machine's end can ask what ended the run, and let go gently for that one |

**Left out, since nothing would act on it:** a word from each thing for what letting go does with
it. The brain's file for this kind of machine says it to the person.

**In the brain** the panel has the five keys for this kind of machine only. On any other they are
Stop, as before.

**On a real line:** a Target for 31 things and a Status of 51 are 515 bytes, 44.7 ms at 115,200 baud
and 3.4 ms at 1,500,000 (computed). The simulation has no line. The slider goes on working, as a
second machine to swap to.

## On the table: its controllers

**Planned, 2027-01-01. Nothing of the layout is built or tested, and no part is chosen. Two readings
were made on a Pico ("Read on a Pico, once" and the point after it, below).** Jon, that day: "the
visionfive2 leaves with me. the picos stay put on the massage table"; and of what stays: "I just
want to fully avoid something bad being hidden on the board that we don't clear then it comes back
onto the board mid massage".

Up to here the table is one machine's end, as the dock has it (`machine-dock.md`, "The parts"), and
the one that is built is a pretend one. A real table has more parts than one small controller has
pins: this one has 51 things to set or read ("Every part"), and the dock's first controller, a
Raspberry Pi Pico 2 W, brings out 26 pins (its datasheet, build date 2026-11-19, 3.2, read
2027-01-01). So there are to be several. How many is `unknown` until motors and sensors are chosen:
five is a guess, and so is which part goes to which in the drawing.

```
                     WITH THE PERSON: unplugs and leaves
┌───────────────────────────────────────────────────────────────────────────┐
│ the brain, a VisionFive 2                                                 │
│                                                                           │
│  wheel, 5 keys, screen ─► PANEL ─ start, stop ─┐                          │
│                                                ▼                          │
│  MASSAGE APP (not trusted) ───── asks ─────► GUARD                        │
│   with its six smaller apps                  map, limits, time on a spot  │
└─────┬────────────────────────────────────────────────────────────────────┬┘
      │ says                                                         hears │
══════╪══════════════════════════ THE PLUG ════════════════════════════════╪═
      │                     STAYS ON THE TABLE                             │
      ├──────────────┬──────────────┬──────────────┬──────────────┐        │
      ▼              ▼              ▼              ▼              ▼        │
┌────────────┐ ┌────────────┐ ┌────────────┐ ┌────────────┐ ┌────────────┐ │
│ the table's│ │ left hand: │ │ left hand: │ │ right hand:│ │ right hand:│ │
│ own        │ │ moving     │ │ tool       │ │ moving     │ │ tool       │ │
├────────────┤ ├────────────┤ ├────────────┤ ├────────────┤ ├────────────┤ │
│ two warmths│ │ along      │ │ press      │ │ the same   │ │ the same   │ │
│ lotion pump│ │ across     │ │ squeeze    │ │            │ │            │ │
│ lotion left│ │ height     │ │ vibration  │ │            │ │            │ │
│ four feet  │ │ two tilts  │ │ heater     │ │            │ │            │ │
│ the bulb   │ │ twist      │ │ suction    │ │            │ │            │ │
│            │ │ distance   │ │ vent       │ │            │ │            │ │
│            │ │            │ │ tool, light│ │            │ │            │ │
│            │ │            │ │ its gauges │ │            │ │            │ │
└─────┬──────┘ └─────┬──────┘ └─────┬──────┘ └─────┬──────┘ └─────┬──────┘ │
      └──────────────┴──────────────┴──────────────┴──────────────┴────────┘

 WITH NO SOFTWARE IN THE WAY: works with the brain and every controller dead

  the bulb squeezed hard ─► pressure switch ─► relay, reset by hand
                                                 │
                                                 ▼
                                  cuts the power that moves things

  then springs, air and a weight: the vent and the pads open, the press is
  slack, the hand is carried up. A heater stuck on is stopped by a thermal
  switch in it, and the vacuum by a relief valve.
```

**No controller speaks for the others.** A first sketch had a head: one controller that the brain
talks to, which passes its words on to the rest. Jon: "the head seems like the clear vulnerability".
It would be one more program between the guard and the motors, with a say over the whole table, and
nothing proves it. So every controller hears the guard itself.

**One line, shared:**

- **A frame says which controller it is for,** and that one checks it as the machine's end does
  today. Every message after Hello already does: it carries the machine's own number and its serial
  number, and one meant for another machine is refused (`machine-dock.md`, "What the dock says").
  The brain's first question, who is there, names nobody. So it is that question which needs a name:
  a new field and a new version of the dock's words, with the reader's proof to be done again
  (`machine-dock.md`, "What is built"). Not done.
- **Only the brain is to put anything on the wire that the controllers listen to,** so that no
  controller can tell another what to do. The wiring alone doesn't make it so: a pin that listens
  can be made to drive by the program on its chip (RP2350 datasheet, 3.1.3). So each controller
  needs a part between the wire and its pin that passes a signal one way only. None is chosen.
- **A controller answers only when the guard asks it by name.** One that talks out of turn spoils
  the others' answers. The guard then hears nothing it can read and stops the table, as it does
  today when answers are late (`machine-dock.md`, "Open"), and each controller lets go by itself
  when the guard falls silent ("Letting go"). How several put their answers on one wire back, each
  off it while another speaks, is not planned.
- **One Stop is for all of them.** Today the guard says Stop again until a Status that answers it
  says the machine has stopped (`machine-dock.md`, "What the dock says"; `riscv-computer/dock.toml`,
  `dock-brain-stop`, `tested`). How it hears that from each of several is not planned.
- **The table is whole only when each has said what it has.** With one missing, nothing starts.

This is how Modbus shares a serial line: one master, up to 247 devices with an address each, none of
which speaks unasked, a broadcast that gets no answer, and a check on every frame (*MODBUS over
Serial Line*, V1.02, 2.1, 2.2 and 2.5.1.2, read 2027-01-01). Its words aren't used here: the dock's
have a proved reader.

**A line for each controller was the other way,** and is not chosen. The brain's chip has six serial
ports (JH7110 datasheet, V1.63, 2.9.2, read 2027-01-01), and this plan has switched on one besides
the console's (`machine-dock.md`, "The second serial port"). It would make the plug bigger and give
the guard five ports to serve in its turn. It would take away what is open here only because the
line is shared: the name, the part that keeps a controller off the others' wire, answers spoilt by
one that talks out of turn, and the loader's sharing.

**Nothing kept on the table.** The rule that Jon's words ask for: nothing that ran before has a say
in what runs now. So the brain loads each controller's program into its memory at every plugging in,
and a controller starts from nothing else. A chip like the Pico's has four places where something
can last (RP2350 datasheet, build-date 2026-11-19, read 2027-01-01). Its ROM is the program built
into the chip, which runs first at every start, and the ROM's loaders are its ways of taking a
program from outside:

| where | how long | what is to close it |
|---|---|---|
| its memory: the main one, what the datasheet calls "XIP cache and USB RAM" (5.2.2), and the ROM's own (4.3); "a small amount of logic that is always powered on" (6.2.1); and registers that some resets leave as they were, the watchdog's among them (5.2.4, 12.9.5) | while it has power | the controllers' power is to be cut at every plugging in, before anything is loaded. That a cut clears the registers is the datasheet's (12.9.5, 7.3.1), how long it takes to clear the memory is `unknown`, and neither is measured here. What cuts it is not planned (below). The ROM's emptying of the memory on its way to its loaders (5.2.2) doesn't close this: with the power kept, the ROM first does what the last program left in those registers, and so started that program again in the trial ("With the power kept", below) |
| flash | for ever | it is never to be started from: the chip's ROM is to take the program each time. Best is a board with no flash on it |
| the one-time memory, whose bits can be set and never cleared | for ever | it can't be cleaned, so it is to be looked at: the fresh program reads it out, the brain holds that against its record of the controller, and the program locks it against writing until the next reset (10.8). The guard starts nothing on a table with a controller that differs |
| a part with a memory of its own, such as a motor with its driver built in, or the Pico 2 W's radio chip | `unknown` for each | a plain part is preferred. None is chosen |

- **The ROM has a loader for this:** "a minimal interface for bootstrapping a flashless RP2350 from
  a simple host, such as another microcontroller", on two of the flash's pins at 1 Mbaud (5.8). A
  Pico 2 W doesn't bring those pins out (its datasheet, 2.1 and 3.2), and its flash is soldered on.
  So that loader needs another board with this chip, and no flash on it. One is sold by a small
  maker, 8086 Consultancy, through Lectronz (found 2027-01-02 in one search; not bought, and what is
  on it is known here from its listing alone, which is not kept). The same maker has a library that
  loads "a flashless RP235x" by this loader (`8086net/CircuitPython_UARTboot`, its README). And one
  RP2350 has loaded another this way down ten metres of RS-485, with a start that takes "a second or
  so" (Hackaday, "Exploring The RP2350's UART-Bootloader", 2025-05-11, on Thomas Pfister's account,
  which was not read here). The other ways into a Pico 2 W's memory, USB as on the bench and its
  debug port (its datasheet, chapter 1), were not weighed for the table.
- **That loader's speed is one the brain's second port doesn't make. Three other ports of its chip
  may.** It is "fixed at 1 Mbaud", and the host has to be within 3% of it (5.8, 5.8.1). The brain's
  second port makes 1,500,000 and 750,000 baud and misses the speeds between (`machine-dock.md`,
  "Open"), with its own whole-number divider; whether it has a finer one was not read. Ports 3, 4
  and 5 each have a divider before them that it lacks, counted in 256ths, of half a PLL's clock
  (JH7110 manual, preliminary V2, tables 5, 149, 153, 155 and 157; its datasheet, 2.9.2: "Use the
  fraction in SYSTOP_CRG"; that the low eight bits are the fraction is a comment in its maker's
  Linux driver, `clk-starfive-jh7110-gen.c` at 6d6aee0, and U-Boot v2026.10's driver takes the eight
  above them as the whole part; read 2027-01-02). By U-Boot v2026.10's tree for boards with this
  chip (`jh7110-common.dtsi`) that PLL is PLL2, which its table has at 1,188 or at 1,228.8 MHz. At
  the first a division by 12.375 gives 48 MHz, of which the port's own divider makes 1,000,000 baud
  at 3, and the 1,500,000 of today's line at 2. At the second both come out 0.006% low (computed).
  The chip's pin switch has these ports' signals beside the second port's, so the header's pins in
  use today can carry them. Ports 4 and 5 have the two signals that hold a sender back, and port 3
  doesn't (Linux v6.18, `jh7110-pinfunc.h`). None of it was tried: those ports were not switched on,
  and which speed PLL2 has on the board was not read. The RP2350 datasheet's way round is a slower
  crystal on the controller's board, with the speed scaled to it (5.8.1): 9 MHz for 750,000
  (computed). Neither is planned. And the loader has no check of what arrived but to read it back
  (5.8.2, 5.8.3).
- **On the bench it is done by hand today:** a person holds the Pico's button, its ROM clears the
  memory and takes the program from the Mac over USB, and the flash isn't started
  (`machine-dock.md`, "The trial of the Pico alone"). So the Pico 2 W stays the board to develop on.
- **Read on a Pico, once** (`measured`: record `2027-01-01-pico2w-clean-start`, lab log 141 to 144).
  It had run a program from its memory for hours, and was unplugged and plugged in again with its
  button held. Then all 532,480 bytes of its main memory read as zero. Its flash was byte for byte
  what it was the day before, after eleven loads into its memory. Its one-time memory has its first
  copy now, 23 of its 4,096 values set, with nothing earlier to hold it to. **What emptied the
  memory this can't tell:** the Pico was unplugged and the ROM's way to the loader was taken, and
  whether the chip lost all of its power is not known either, since its wires to the VisionFive 2
  were not asked about. And the flash that every load left alone holds a program that this plan
  never put there. By the ROM's order that is what starts when the button isn't held and nothing in
  the registers says otherwise (5.2.2); it was not started here. That is the second row above, on
  the Pico on the bench.
- **With the power kept, the way to the loader empties the main memory, and the program before it
  still has a say** (`measured`, once: record `2027-01-01-pico2w-memory-trial`, lab log 145 to 147).
  A small program (`pico/memory-trial`, with what it does in `firmware/memory-trial`) was loaded
  into the Pico's memory. It filled 462,848 bytes with a pattern: all of the main memory past the
  first 68 kB, which are set aside for the program. Then it had the watchdog start the chip again
  where the program lies. Started so, it counted the words that still held the pattern, and had the
  watchdog start the ROM's loader. The loader told the count, as one of two numbers it keeps of the
  last start (5.4.8.17 and 5.4.8.24): all 115,712 words were still there. Then all of the main
  memory read as zero. So that start by the watchdog left the memory as it was, and the way to the
  loader emptied it. By the datasheet it was a reset of the system and not of the chip (12.9.4).
  **Two things are not emptied.** The ROM did what the program had left in the watchdog's registers
  before it did anything else: that is how the program was started the second time, and the
  datasheet has it so (5.2.2, 5.2.4). And the count came through: the loader told the Mac a word
  that the program had chosen, after the memory was empty. Whether a program loaded next could read
  it was not tried. So with the power kept the ROM's emptying is no clean start, and the power cut
  of the first row is what the rule rests on. Not tried: a second run; the ROM's other loader, on
  the flash's pins, which a board with no flash would use; a reset by the chip's RUN pin, which by
  the datasheet clears the watchdog's registers and the always-on ones with the power kept (7.3.1,
  12.9.5); a reset of the chip by the watchdog; a second Pico. Not read: the chip's smaller
  memories. The count is the program's own word: its logic is `tested` on a computer (the five tests
  of `tentzhen-memory-trial`), and its whole text is held by `the_memory_trial_has_no_radio_in_it`
  in `tentzhen-repo`.
- **How long the power has to be off** is `unknown`. On another maker's chips a cut of "a few
  hundreds of microseconds" "leaves the data in SRAM intact" (Obermaier and others, arXiv
  2008.09710, read in part). **And what a wire held high by the brain feeds into a chip whose power
  is cut is `unknown`.** Of the chip's pins, the Pico 2 W's datasheet says that the four that can
  read a voltage "leak" into its supply when it is unpowered, and that voltage "can safely be
  applied" to the others (3.2). Whether anything in the chip is kept by that is not said there.
- **The controllers keep their own power when the brain is pulled out,** since letting go is theirs
  to do. The drawing's relay cuts the power that moves things; the controllers' own is another
  matter. What cuts that at the next plugging in is not planned, nor what the cut does to a letting
  go still under way.
- **A controller that starts again in the middle has nothing to run.** After a reset with nothing
  left in the registers, the ROM of a board with no flash goes to its loader and empties the memory
  (5.2.2), and with the brain gone nothing loads it. What its parts do then is not planned. The
  bench's trial program has the ROM start it again from the memory after each reset
  (`machine-dock.md`, "The trial of the Pico alone"): whether a controller on the table may do that,
  against the rule above, is not decided.
- **The ROM's loader has no names, so only one controller may be in it at a time.** Every chip is to
  answer each command with an echo (5.8.2), and five would answer at once. A chip held in reset by
  its RUN pin drives neither of the loader's two pins, which are pulled up (9.3). So the brain could
  hold all but one there and load them in turn, which takes a way to each one's RUN pin. Whether
  that works is `unknown` and was not tried, as is that a controller already running stays quiet
  through the bytes meant for the next one's loader. How a controller with nothing kept in it learns
  its name is not planned either. Pins tied high or low on its board would do.
- **The brain's end of that loader is written, and so is a stand-in for the loader. Neither has met
  the ROM.** The routine (`firmware/loader`) waits for the loader's word, knocks, writes the program
  32 bytes at a time, reads all of it back, and only then has it started. An answer it did not
  expect ends the load (`tested`, on a computer: the tests of `tentzhen-loader`, among them
  `the_bytes_on_the_wire_are_the_datasheets`, whose bytes were written out by hand from 5.8.2 and
  5.8.3, and `an_answer_that_is_another_byte_ends_it_wherever_it_comes`). Its far end in those tests
  is the stand-in, written from the same reading of the datasheet: what was misread is wrong in
  both, and no test here can find it. Its three waits are chosen, not measured: half a second for
  the loader's word, 20 ms for an answer, a quarter of a second of quiet after the start. Nothing on
  the brain runs it yet. The program that is to drive one of the brain's ports with it is not
  written.
- **Those tests can't tell two loaders from one.** Two that are let out of reset in the same moment
  take the same program and answer with the same bytes, which on the tests' wire is what one says
  (`two_that_wake_together_are_not_told_from_one`). One that wakes in the middle of another's load
  is noticed, except where its word falls on zeros being read back. Then the load ends well, and the
  second is left a loader with nothing in it (`one_that_wakes_in_the_middle_of_a_load_ends_it`,
  `one_that_wakes_unheard_is_left_with_nothing_in_it`). So that only one is awake has to be held by
  the reset lines, below the routine. On the tests' wire a low from either of two senders is what
  the wire carries. What two of the chip's pins give when they drive one wire against each other was
  not modelled, and is `unknown`.
- **A stand-in on the Pico 2 W we have, for the brain's half.** `pico/loader-stand-in` lies at the
  top of the chip's memory, takes what it is sent from the memory's first byte as the ROM's loader
  does, and has the ROM start it. It is built, and has run on no chip: that it starts, that it keeps
  up at 1,000,000 baud, and that the ROM then starts what it took in are `unknown`. It differs from
  the datasheet's loader in three things, each on purpose. It has 448 kB of room, not 520. It starts
  the chip again only if what it took in has a block begun and ended, because a ROM that finds no
  program in the memory goes on to the next place it starts from (5.8.3), which on a Pico 2 W is its
  flash (`only_what_has_a_block_begun_and_ended_is_started`). Its look is less than the ROM's own,
  so a program that the ROM refuses would still end in the flash's. And it gives the ROM its room
  alone to look through, since the ROM looks through all it is given and the stand-in has a block of
  its own (5.1.5.1; `the_words_for_the_start_are_the_datasheets`). Its radio is off first, and its
  text is held whole (`the_loader_stand_in_has_no_radio_in_it`). Run with the brain, it would show
  the brain's half: that one of its ports makes the speed, and that the routine gets a program down
  a wire. The ROM's own loader it can't show. That takes the board with no flash.
- **What there is already for the host's end.** One RP2350 that loads another by this loader is
  among the chip maker's examples in C (`raspberrypi/pico-examples`, its README: `uart_boot`, "A
  bootloader which boots a separate RP2350 using the UART boot interface"), and the board's maker
  has theirs in CircuitPython (above). No Rust crate for it was found (one search, 2027-01-02).
  Neither was read beyond its README, and no code of theirs is here.

**What this doesn't stop** is a brain gone wrong that loads something bad today. The ROM can check
a signature, but not for the cores that this plan's programs run on: it "does not implement secure
boot for RISC-V processors" (10.3), and "Enabling secure boot disables the RISC-V cores" (3.9). On
the chip's Arm cores, with it, a program that this loader takes "must be signed" (5.8.5). That needs
a key's mark written into the one-time memory, which can't be undone and is Jon's to approve
(`CLAUDE.md`). Not decided. Until then what holds is what needs no software: the relay, the springs
and the cut-offs.

**And a controller's own limits come with its program.** The dock has the limits "on both sides",
and asks of the machine's end that "it keeps its own limits, whatever it is told"
(`machine-dock.md`, "Plugging in" and "What the dock says"). With nothing kept on the table, what a
controller knows of itself is in the program that the brain brought, so its limits are no second
check on that brain. How the brain knows which table it is plugged into, before anything on the
table can say so, is not planned.

**The brain is the other board.** Today the Mac loads its memory each time, and nothing is written
to it. One that starts by itself has storage of its own, and the same question (`machine-dock.md`,
"Open").

**A controller is believed for its own parts,** as the dock believes its one today
(`trusted-base.toml`, `controller`). seL4's proofs are of its kernel, on the processor that runs it
(`Verification/assumptions.html`, read 2027-01-01): a controller down a wire is outside them. What
this page has against a wrong reading is a second one ("Letting go"). **With several controllers
three things are to be planned again.** The pairs: two readings from one controller are no check on
that controller, and no controller can hear another, so where two of them read a pair, only the
guard sees both. In the drawing's guess a hand's suction and its gauges are on one controller. The
order of letting go: the hand is to lift only when there is no suction, and in the drawing's guess
the suction is one controller's and the height another's. Whether the latch that the suction holds
is enough for that is not planned. And a fault: the machine's end is to end its run itself on one
(`machine-dock.md`, "What the dock says"), and of several, the one that finds it ends only its own.
None of the three is planned.

**In no step yet** ("The order of work"). It needs a name in the brain's first question and the
reader's proof again; the bounded checks of the dock's run rules again, which are of one machine's
end, or of the brain's with one machine (`riscv-computer/dock.toml`, its `check` lines); the guard
asking several in turn; the plug's wire to each controller (`machine-dock.md`, "What the dock
says"); a loader, a board, and one motor first (`machine-dock.md`, "The stages"). How long a round
of five takes on the line is not computed. Whether five listeners on one wire hold at the line's
1,500,000 baud across a table is `unknown` and has to be measured: Modbus allows 32 devices on a
line without a repeater, with line drivers that a Pico doesn't have, and the speeds its guide
requires are 9,600 and 19,200 (the same guide, 3.2 and 3.4.1).

## Pulses from the brain's own chip

**Measured once on the boards, 2027-01-02 (record `2027-01-02-vf2-pico2w-pulses`): the chip's own
pulses came as evenly beside a running brain as without one, to the meter's microsecond.** Jon, that
day, of a table with no controllers between the brain and its motors: "trying to take away areas
where things could hide/make the schematic more pure"; and then: "let's settle the motors with one
measurement of pulse timing from the brain."

Each controller above is a program that nothing proves, with a memory of its own. Without them the
brain's own pins would be on the motors' drivers. No such table is planned here. One question comes
before any of it. A driver of the kind that takes a pulse for each step of its motor moves the motor
as evenly as the pulses come, and none is chosen. Can the brain make them come evenly?

**Not from a program of the brain's.** Its parts take turns. The panel and the guard each run for
one of the kernel's ticks and wait five; the app and the table run two and wait four
(`riscv-computer/system/brain-star64-policy.toml`). A tick is 2 ms (`TICK`,
`riscv-computer/system/src/lib.rs`). So a round is 12 ms, and the guard is stopped for 10 of them. A
part that made the pulses itself would make none while it waits. That the board keeps such turns, to
within 6 microseconds, is `measured` for step 3's schedule (record
`2026-12-27-vf2-step3-turns-on-the-board`), and for the brain's it is not.

**From a block of the chip that makes them by itself.** The chip has eight pulse outputs with a
32-bit count (JH7110 datasheet, V1.63, 2.9.10). Its maker's Linux driver sets one with two numbers:
a pulse's length in counts of a clock, and that length less the time the pin is to be high
(`pwm-starfive-ptc.c`, at 6d6aee0 of the maker's branch `JH7110_VisionFive2_devel`; nothing is taken
from it but where the registers are and what their bits are). By that arithmetic the pin is low up
to the first number and high from there to the second, where the count begins again. The block's own
paper was not read. Once it is set, no program is in the way. Where the block is in the chip's
memory is from Linux v6.18 (`jh7110.dtsi`, `pwm@120d0000`, a node that is marked disabled there);
its clock's switch and its reset are from the chip's manual (preliminary V2, tables 122, 194 and
198); and the number that puts its first output on a pin is from Linux v6.18 (`jh7110-pinfunc.h`).
All were read 2027-01-02. Four things no paper that was read could settle: how fast its clock is on
this board, whether a pulse takes the count that was written or one more, what the pin does while
the rate is changed, and whether the block is as those papers say at all.

**The measurement** is `cargo xtask board-pulses` (`riscv-computer/xtask/src/pulses.rs`), with
U-Boot at its prompt and no seL4. It switches the block on, puts its first output on pin 35 of the
header, and has a meter time the pulses: at four rates, the slowest a fiftieth of the fastest; then
ten times while the same rate is written again as the maker's driver writes one, which begins the
count again; then ten times while the second number alone is moved up and back down, with the count
left running. It leaves the pulses on. Then the brain is started from the same prompt as before
(`board-brain`), and `cargo xtask pulse-watch` takes the meter's reports while the brain's parts
take their turns. That second run is the one that answers the question: the pulses are to come as
evenly beside a running brain as without one.

It writes nothing unless the block is held in reset, the pin is not in use, and the meter reads its
pin high and still. If anything goes wrong after that it puts every word back. Both are `tested`
against a pretend board (`nothing_is_written_where_a_run_is_not_to_begin`,
`what_goes_wrong_after_the_first_write_has_every_word_put_back`). That board's block does what the
paragraph above says, so it and the tool are from one reading, and what was misread is wrong in
both.

**What it found,** in one run on 2027-01-02 (`measured`, record `2027-01-02-vf2-pico2w-pulses`;
every time is by the Pico's own count of microseconds):

- The block's words are where the papers have them: they read back as they were written, and pulses
  came at each of the four rates. Its clock is 49,499,111 Hz by the meter's crystal, and a pulse
  takes one count more than the number written.
- At one rate, every time from a pulse to the next was within two microseconds of the rest: 1010 to
  1011 µs, 201 to 203, 50 to 51, and 20 to 21.
- Written again as the maker's driver writes a rate, which sets the count to 0, a time of up to 101
  µs came where the rest were 50 to 51. With the second number alone moved and the count left
  running, every time was from 50 to 53 µs, which are the two rates' own, and no stretch was without
  pulses. That was so in four more runs of the measurement that day, and not in a sixth: there the
  pulses ended at the second move, back down to 2,500, and did not come again through the eight
  moves that were left, 17 reports, until the tool set the rate anew with the block standing still
  (`measured`, record `2027-01-02-vf2-pico2w-pin-from-reset`, `moved`; lab log 198). Why is
  `unknown`: the count was not read while they were gone. So a rate is not to be changed by moving
  the second number down with the count left running. The brain's driver does not: it writes both
  numbers with the block standing still (`a_rate_is_begun_with_the_block_standing_still`, in
  `riscv-computer/jh7110-pulses`).
- Beside the brain, from before it was started until after its massage had gone to its end, 313
  reports one after another held 4,924,480 times, each 50 to 51 µs: as in the 250 reports taken
  while U-Boot took the image in. None was 4 µs from the first of its report, and no stretch was
  without pulses.

So the pulses came as evenly beside a running brain as without one, to the meter's microsecond, in
what the meter saw: its times add up to 99.3 % of the watch, and the rest fell between two
stretches. It is one run, on one board, at one rate beside the brain.

**The meter** is the Pico 2 W, with the wire from pin 35 on its GP5, where the line's trials had it
(`machine-dock.md`, "A Pico 2 W as the adapter"), and a ground. Its program only listens: it drives
no pin but the radio's switch, which it holds low (`pico/pulse-meter`;
`the_pulse_meter_has_no_radio_in_it`). So no wire can join two pins that both drive. It takes the
time from one rise of the pin to the next by the chip's count of microseconds, in stretches of 8 ms,
and every hundred stretches tells how many it took, the least, the most and the sum
(`firmware/pulse-meter`, `tested` on a made-up pin: `a_steady_train_is_told_as_it_is`,
`one_long_time_among_many_is_found`). It ran on the Pico 2 W for that one run, as it then was: the
record has its program's sha256. Since then it has been given a count of every rise as well (step 3,
below), and as it is now it ran on the Pico once more (record `2027-01-02-vf2-pico2w-counted`).

**What it can't show:**

- A time is right to a microsecond and to how long the meter takes to look at its pin once, which is
  not measured. What comes between two stretches is not timed
  (`what_falls_between_two_stretches_is_not_timed`), and in that run it was not seen at all: the
  pulses were not counted, and one that went missing there was missed.
- The meter's clock is its own crystal, which nothing here holds to a better one. The rate it finds
  for the block's clock is by that crystal.
- How long the pin is high in a pulse. The meter times from one rise to the next.
- A part of the brain setting the rate. That takes a partition that holds the block's page: step 2,
  below. It could set the rate in its own turn only: once in a round of 12 ms at the most.
- How many pulses went out. A motor that is moved by counting its steps needs that, and nothing in
  that run read it back: step 3, below.
- The rest of a table with no controllers: what the brain's pins do on a motor's driver before the
  brain has started, a wire for each motor through the plug, a reader for the sensors that give a
  voltage (a search of the chip's datasheet for a converter that reads one on a pin found none), and
  letting go in order once the brain is pulled out ("Letting go"). What of these is being tried is
  in the steps below. The controllers above stay the plan until Jon says otherwise.

**What already exists.** For the block, Linux's driver above. None in Rust was looked for: the tool
has U-Boot write the block's four words. For the meter, a logic analyser is the usual tool, and a
Pico can be made one: sigrok-pico, for the Pico's first chip, and a fork of it for this one that
calls itself work in progress (one search, 2027-01-02; neither was opened). Not used here: each of
the Pico's programs in this repo holds the radio's switch low from its first act and is held whole
by a test, and a program that is fetched is neither.

## A table with no controllers, step by step

**Begun 2027-01-02. Steps 1 to 4 are written, and `tested` on a pretend board and a made-up pin.
Five trials ran on the boards that day, once each (`measured`). In step 3's the brain's count of its
pulses was the meter's (record `2027-01-02-vf2-pico2w-counted`). In the first half of step 1's the
chip's watchdog, fed no more from U-Boot's prompt, ended the pulses 7.98 to 8.04 s after the last
feed (record `2027-01-02-vf2-pico2w-watchdog-stop`). In the second half the brain's guard fed it on
seL4, and the pulses ended 96 to 119 ms after the key at which that guard stops (record
`2027-01-02-vf2-pico2w-watchdog-guard`). In step 2's a part of the brain, on the kernel that does
not print, took the pulses through its four rates from one key to the other (record
`2027-01-02-vf2-pico2w-rates`). In step 4's the pin did not rise from a press of the board's reset
until a brain had run, and read high (record `2027-01-02-vf2-pico2w-pin-from-reset`).** Jon, that
day, once the pulses had been measured: "can we figure all of these out in one arc?"; and then:
"let's start now and everything can just be in one big pr".

The controllers above stay the plan until Jon says otherwise. These steps find out what a table
without them would rest on, one measurement at a time, so that the choice is made on what was seen.
The pulse measurement left open what such a table needs besides even pulses ("What it can't show",
above). Four of those can be tried with what is on the bench now: the VisionFive 2, the Pico 2 W as
the meter, and the wire from pin 35. Two need a part that is not on it. A wire for each motor
through the plug is a matter of the plug, and is not a step here.

| step | what is to be shown | with what | where it stands |
|---|---|---|---|
| 1 | The pulses end when the brain's guard runs no more | the chip's own watchdog, which the guard feeds | both halves are written and `tested` on a pretend board: the trial at U-Boot's prompt, and the guard's own feeding on seL4. Each ran on the boards once (`measured`). Fed no more from U-Boot's prompt, the watchdog ended the pulses 7.98 to 8.04 s after the last feed (record `2027-01-02-vf2-pico2w-watchdog-stop`). Fed by the brain's guard on seL4, the pulses went on, and ended 96 to 119 ms after the key at which that guard stops (record `2027-01-02-vf2-pico2w-watchdog-guard`). Each time the chip started again in its boot ROM |
| 2 | A part of the brain sets the pulses' rate | a partition that holds the pulse block's page | written and `tested` on a pretend board: the driver, the system, and its trial. Its own trial ran on the boards once, on the kernel that does not print: the pulses stood still until the key that begins a run, went through the four rates in their order, and ended at the key that stops it (`measured`, record `2027-01-02-vf2-pico2w-rates`). Its steps ran once before that on the kernel that prints, within step 3's trial (record `2027-01-02-vf2-pico2w-counted`) |
| 3 | The brain knows how many pulses went out | the block's own count, read by that part, against a meter that counts every pulse | written and `tested`: the meter counts every rise, on a made-up pin; the table part counts its own pulses, against a model of the block; and the trial holds the one count to the other, on a pretend board. Run on the boards once: the table part told 264,635 pulses and the meter's chip counted 264,635 (`measured`, record `2027-01-02-vf2-pico2w-counted`), on the kernel that prints |
| 4 | What pin 35 does from the board's reset until the brain runs | the meter | written and `tested` on a pretend board: a tool that tells what the pin did, report by report. Its run was made on the boards once (`measured`, record `2027-01-02-vf2-pico2w-pin-from-reset`): from a press of the reset, through the firmware's load and a brain's start and sitting, the pin did not rise, and read high. Pulses that were on at the press ended at it, with some of their last times cut short. At a second press, with no pulses on, the pin did not rise either. From the boot ROM's asking to U-Boot's prompt it did not rise in five runs (that record and records `2027-01-02-vf2-pico2w-counted`, `2027-01-02-vf2-pico2w-watchdog-stop`, `2027-01-02-vf2-pico2w-watchdog-guard` and `2027-01-02-vf2-pico2w-rates`). Once the chip had started again by its watchdog, in step 1's trial, the pin read high and did not rise |
| later | The pulses end when the brain is pulled out of the dock | a part on the table | not chosen |
| later | A sensor's voltage is read | a converter chip on a bus of the brain's | not chosen |

**Step 1: the stop.** The chip's pulses go on whatever its programs do. That is what makes them
even, and it is also what is wrong with them: a brain that hangs leaves them coming. With
controllers on the table, each is to let go by itself when the guard falls silent ("On the table:
its controllers"). With none, something in the brain's own chip has to end the pulses when the guard
runs no more.

The chip has a watchdog: a count that goes down, which a program begins again in time, and which
starts the whole chip again if no program does. What was read of it, 2027-01-02:

- Where it is, 0x13070000: Linux v6.18, `jh7110.dtsi`, `watchdog@13070000`.
- Its words, their bits, its key, and the order they are written in to start it, to feed it and to
  stop it: Linux v6.18's `drivers/watchdog/starfive-wdt.c` and U-Boot v2026.10's
  `drivers/watchdog/starfive_wdt.c`, which agree. Nothing is taken from them but those. Both say
  that it takes its count twice over to start the chip again (`double_timeout`). By how Linux's
  driver works out the time that is left (`starfive_wdt_get_timeleft`), the first time it has
  counted to nothing it begins again, and the second time it starts the chip again, if its control
  is set to.
- Its two clocks' switches, 0x130201e8 and 0x130201ec, and its two resets, bits 13 and 14 of the
  word at 0x13020304: the chip's manual, preliminary V2, tables 123, 124, 194 and 198.
- How fast it counts: with the board's oscillator, by Linux v6.18's `clk-starfive-jh7110-sys.c`, and
  that is 24 MHz by the board's device tree (`jh7110-common.dtsi`). So a count of 96,000,000 is four
  seconds, and eight until the chip starts again.
- What U-Boot does with it on this board: its driver switches the two clocks on and releases the two
  resets when it is made ready, which U-Boot does for every watchdog as it starts (`initr_watchdog`
  in `drivers/watchdog/wdt-uclass.c`, and `starfive_wdt_probe`, both at v2026.10). By that file it
  starts a watchdog only where it is built to or the device tree asks, and it feeds only one that it
  started itself. U-Boot's own words as it starts on this board are "Not starting
  watchdog@13070000", in this lab's recordings of it, which are not in the repo. That the two resets
  are released under this firmware is `measured` (records `2026-12-26-vf2-guard1-timer-in-reset` and
  `2027-01-02-vf2-pico2w-pulses`: the word read 1fff9fff). The clocks were not read.
- Not read: the watchdog's own paper. Not known from any paper that was read: what the chip's start
  by its watchdog does to the block that makes the pulses and to the pin, and what the board does
  after it. What one run showed of that is below.

**The trial** is `cargo xtask board-stop` (`riscv-computer/xtask/src/stop.rs`), with U-Boot at its
prompt, no seL4, and the pulses on as `board-pulses` leaves them. It loads and starts nothing. It
does four things, in about a minute:

1. It takes the count's rate. The watchdog counts from the most there is, not set to start the chip
   again, and its count is read twice, three seconds apart by this computer's clock. Then it is
   stopped. If the rate is not the papers' within a tenth, the trial ends there: a watchdog whose
   rate is not known is not set to start the chip again.
2. It starts the watchdog as the maker's drivers start it, with four seconds to count and set to
   start the chip again.
3. It feeds it once in each of thirty reports of the meter's, 24 seconds, which is three times what
   the papers give an unfed one. Each report is to have pulses in every stretch.
4. It feeds it once more, and no more. The meter tells when the pulses ended, and what its pin read
   in the three reports after. The board's own line tells whether the chip's boot ROM asks for a
   program, as it does after a reset.

When the pulses ended is given as a least and a most after the last feed. The meter begins its
reports again once that feed is done, so the stretches that it counts are all after the feed, and
each is no shorter than its program makes it: that gives the least. The most is by this computer's
clock, from before that feed was begun until the report with the first stretch without pulses was
got. The trial says whether the two hold the time that the papers give, which is the count twice
over at the rate that was found.

It writes nothing unless steady pulses come to the meter, and none of the watchdog's words if the
watchdog is on already. If anything goes wrong while U-Boot still answers, it stops the watchdog and
puts back every word that it changed; if U-Boot answers no more, it says so, and says what the
board's line gave. A chip that has started again has lost what was loaded into it, so the firmware
is loaded again before anything else is asked of the board.

All of that is `tested` against the pretend board of the pulse measurement, which now has a watchdog
(`riscv-computer/xtask/src/tests/stop.rs`; among them
`a_watchdog_that_is_fed_lets_the_pulses_go_on_and_one_that_is_not_ends_them`,
`a_count_at_another_rate_is_not_set_to_start_the_chip_again`,
`a_rate_is_within_a_tenth_of_the_papers_to_the_count`,
`a_watchdog_that_counts_once_over_is_told_apart` and
`pulses_that_end_with_u_boot_still_there_are_said`). That watchdog does what the two drivers say, so
it and the tool are from one reading, and what was misread is wrong in both. The pretend's time goes
faster than the tool's, so it waits for the tool where the tool's turn is; the boards do not. It
keeps its own record of when the tool looked at its clock, of when each word was written and of when
the meter told each line, and the tests hold the rate that the tool found, how far apart its feeds
were, and its least and most to that record, to the number.

**What the boards showed,** in one run on 2027-01-02 (`measured`, record
`2027-01-02-vf2-pico2w-watchdog-stop`; lab log 166 to 172):

- **The count's rate.** The watchdog's count went down 23,903,085 to 24,090,445 a second by the
  Mac's clock. The papers give 24,000,000.
- **Fed, the pulses went on.** With four seconds to count and a feed in each of thirty reports, 24 s
  in all, every stretch had pulses, each 50 to 51 µs apart.
- **Fed no more, they ended** 7.98 to 8.04 s after the last feed. The count twice over takes 7.97 to
  8.03 s at the rate that was found.
- **The chip started again.** The board's line gave the boot ROM's own first line, and then its
  asking for a program.
- **The pin after that** did not rise, in the 3 reports that the trial takes and in 12 more, and
  read high at the end of each. Whether it was driven high or let go is not told: the meter pulls
  its pin up.

That is one run, with the build tool feeding from U-Boot's prompt, and eight seconds from the last
feed to the stop.

**What the trial can't show:**

- That the guard feeds the watchdog. Here the build tool does, by typing at U-Boot. The second half,
  below, has the guard do it.
- That the pulses end soon enough. Eight seconds is what this trial counts, so that a feed that is
  typed at U-Boot a line at a time is never late. What the guard gives it is a tenth of a second,
  below.
- A brain that is pulled out of the dock. The watchdog is in the brain, and goes with it. What the
  table's end of the wire does then is the first of the two later steps.
- A chip that is not started again by its watchdog at all, for a reason the trial does not make: it
  says so if it sees it, and says no more.
- Anything of the meter's that the pulse measurement could not show, above.

**The second half: the guard feeds it.** Written 2027-01-02, and `tested` on the pretend board. It
ran on the boards once, that day ("What the boards showed of the guard", below).

- **The driver** is `riscv-computer/jh7110-watchdog`. It starts the watchdog and feeds it, with the
  words that the maker's drivers write, in their order. It reads the watchdog's control and writes
  four of its words, and no other, and it has nothing that stops a watchdog. It is `tested` against
  a model written from the same reading (`starting_stops_it_sets_it_and_has_it_count_last`,
  `feeding_clears_it_and_gives_it_its_count_once_more`,
  `a_watchdog_that_is_not_fed_starts_the_chip_again_at_twice_its_count`, in that crate).
- **The system** is `brain-watched`: the brain with its pretend table beside it, for the board
  alone. Its guard maps the watchdog's first page besides, and no other part does. Its policy is the
  board's, word for word, and after it that page, which the guard alone may read and write
  (`riscv-computer/system/brain-watched-star64-policy.toml`;
  `the_watched_brain_is_the_board_s_with_the_watchdog_s_page_for_the_guard_alone`). A part that may
  write the watchdog may end every other part's run, and may keep the chip from being started again.
  Here that part is the guard, which every run rests on already.
- **What the guard does with it** (`riscv-computer/brain/src/main.rs`): it starts the watchdog with
  50 ms to count, feeds it at once, and feeds it at the end of each of its turns, which come once in
  12 ms. Left unfed, the watchdog is then to start the chip again after 100 ms by its papers. That
  is as long as the guard itself gives a panel whose count stands still. The two numbers are this
  plan's, from no measurement, and Jon has not chosen them.
- **For the trial alone**, that guard stops for good on purpose at the end of the turn in which a
  run has begun (`falls`, in `firmware/menu/src/stands.rs`;
  `a_guard_that_is_to_stop_for_good_stops_when_a_run_begins_and_not_before`). No other description
  of the brain gives the role in which it does, and no brain for use is to have it.

**Its trial** is `cargo xtask board-watched` (`riscv-computer/xtask/src/watched.rs`), with U-Boot at
its prompt, the pulses on as `board-pulses` leaves them, and the image that `cargo xtask board
brain-watched` built in the board's memory. It loads nothing:

1. It types nothing unless steady pulses come to the meter.
2. It has U-Boot look at the image and the timer, as for every brain, and then give the watchdog its
   two clocks and release its two resets, since the guard's partition holds neither. It writes none
   of the watchdog's own words. If the watchdog is on already, or is not reported out of reset,
   every word is put back and nothing is started.
3. It starts the image. By the brain's screen it has someone lie down on the pretend table, and says
   that every tool is clean, so that the next key begins a run.
4. It reads what the meter told meanwhile, and thirty reports more, 24 seconds, in which it does
   nothing. None of them may have a stretch without pulses. The guard is feeding the watchdog all
   that time.
5. It sends the key that begins a run, at which this guard stops. The meter tells when the pulses
   ended, as a least and a most after the key was sent, and what its pin read in the three reports
   after. The board's line tells whether the chip's boot ROM asks for a program: it does if the
   line ends with two `C` or more, since the brain's own screen can end with one.

The trial says whether its least and most hold what the papers give, which is 90 to 162 ms after the
key: the watchdog's 50 ms twice over, a tenth either way for its rate, and at the most 50 ms more
for the key's way to the guard. A run whose pulses end before the key, go on after it, or end and
come again is refused, and says which.

All of that is `tested` on the pretend board (`riscv-computer/xtask/src/tests/watched.rs`:
`the_guard_feeds_the_watchdog_and_the_pulses_end_once_it_has_stopped`,
`nothing_is_started_with_no_pulses_another_image_or_a_watchdog_that_is_on_or_held`,
`a_run_whose_pulses_end_early_or_go_on_or_come_again_is_refused`,
`a_watchdog_that_bites_at_once_and_a_pin_that_reads_low_after_are_told_as_they_are` and
`the_pulses_end_when_the_papers_say_if_90_to_162_ms_is_within_what_was_found`). On it the brain's
own four parts take their turns, and the pretend guard feeds the pretend watchdog through the
brain's own driver. What that guard does with the driver, and when it stops, is written there a
second time, from a reading of the brain's program. The program itself is built for seL4 on both of
the board's kernels, under its policy (`the_brain_is_built_for_the_board_under_the_board_s_policy`),
and what its guard does in this role ran on the board once (below). As with the first half, the
tests hold the tool's least and most to the pretend's own record, to the number.

**What the boards showed of the guard,** in one run on 2027-01-02, with the brain on the verified
kernel (`measured`, record `2027-01-02-vf2-pico2w-watchdog-guard`; lab log 175 to 183):

- **The watchdog was as U-Boot leaves it.** Its two clocks read on, its two resets read released,
  and it was not on. The tool wrote none of its words.
- **With the guard feeding, the pulses went on**: while the image was started, and for 24 s more,
  every stretch had pulses, each 50 to 51 µs apart.
- **When the guard stopped, they ended** 96 to 119 ms after the key was sent. The papers give 90 to
  162 ms.
- **The chip started again.** The board's line ended with the boot ROM's own first line and its
  asking for a program. After that the meter's pin did not rise, in 3 reports and 12 more, and read
  high at the end of each.

That is one run, and the guard stopped by the trial's own making.

**What the second trial can't show:**

- Which of two things happened when the pulses go on after the key: a guard that did not stop, or a
  watchdog that started nothing again. It says that it was one of them.
- How long the key takes to reach the guard. The 50 ms it is allowed is not measured.
- The watchdog's rate. It is not taken here: the first trial takes it.
- That a tenth of a second is soon enough for a table, or too soon for a brain whose guard is late
  once. The number is this plan's.
- A guard that goes on taking its turns and does wrong. The watchdog tells only that its turns have
  ended, by whatever ends them: its own stop, a fault, or a kernel that runs it no more. The trial
  makes the first of those alone.
- What the pin does from the chip's start until a brain runs again, which is step 4, and a brain
  that is pulled out of the dock.

**What already exists.** For the watchdog, the two drivers above, in C. A search for one in Rust,
for seL4 or for its driver framework gave Linux's driver and its patches, and no other (one search,
2027-01-02; none of its results was opened). A watchdog in the path of a motor's pulses is an old
idea: by the summaries of one search that day, there is a patent on a drive whose watchdog blocks
the pulses while its processor runs on (US11502629), and there are motor drivers with a watchdog
input of their own. None was opened, and none is said to be a chip's own watchdog ending that chip's
own pulses. U-Boot has a `wdt` command, and this build has it. It is not used: the trial is to write
the words that the guard will write.

**Step 2: a part of the brain sets the rate.** Written 2027-01-02, and `tested` on the pretend
board. Its own trial ran on the boards once, that day, on the kernel that does not print ("What the
boards showed of the rates", below). Its steps ran once before that, within step 3's trial and on
the kernel that prints ("What the boards showed", further below).

- **The driver** is `riscv-computer/jh7110-pulses`. It writes the four words of the block's first
  output, and reads one of them, the count (step 3). A rate is begun as the pulse measurement wrote
  one from U-Boot's prompt, with the block standing still: the two numbers, the count to nothing,
  and the control to run. Asked for the rate that is set, it does nothing: the same rate written
  again while the block ran gave times of up to twice a pulse's (`measured`, record
  `2027-01-02-vf2-pico2w-pulses`). Since step 3 it ends every pulse whole, which puts a gap where a
  rate is changed ("The brain's half", below). It is `tested` against a model of the block, written
  from the maker's driver, from what the measurement found, a pulse of one count more than the
  number written, and from the file of the open design that is named below
  (`a_rate_is_begun_with_the_block_standing_still`, `the_same_asked_again_does_nothing`,
  `the_pin_goes_high_a_count_after_the_first_half_of_each_pulse`, in that crate).
- **The system** is `brain-pulsed`: the brain with its pretend table beside it, for the board alone.
  Its table part maps the pulse block's first page besides, and no other part does. Its policy is
  the board's, word for word, and after it that page, which the table part alone may read and write
  (`riscv-computer/system/brain-pulsed-star64-policy.toml`;
  `the_pulsed_brain_is_the_board_s_with_the_pulse_block_s_page_for_the_table_part_alone`). A part
  that may write the block may step whatever pin 35 is wired to, at any rate, whatever the guard
  says. Here that part is the pretend table's, which stands where a machine's own controller would,
  and is believed as one is. By where the maker's driver has them, the page holds the words of four
  of the block's eight outputs, and the driver here writes the first's alone: nothing but that
  driver keeps the part from the other three. What pins those are on under this firmware, if any,
  was not looked at.
- **What the table part does with it** (`riscv-computer/brain/src/main.rs`): it has the block stand
  still before its first turn, and at the end of each turn sets it to what the run that is on, or
  none, is to have (`pulses`, in `firmware/menu/src/stands.rs`;
  `the_pulses_stand_still_with_no_run_on_and_go_through_four_rates_while_one_is`). With no run on
  that is nothing. With one on it is four rates, of 50,000, 10,000, 2,500 and 1,000 counts to a
  pulse, each for four seconds from when the run began, and round again. Those are the four that
  were measured from U-Boot's prompt. The rates and the four seconds are this plan's, for the trial
  alone: a rate jumps to the next with no ramp, which is no way to move a motor. Since step 3 the
  last pulse of one rate and the first of the next are a turn of the part's apart, 12 ms, or a
  little more.
- **The two trials are apart.** This system's guard feeds no watchdog, and the watched system's
  table part sets no pulses. A brain with both is not written.

**Its trial** is `cargo xtask board-pulsed` (`riscv-computer/xtask/src/pulsed.rs`), with U-Boot at
its prompt, the pulses on as `board-pulses` leaves them, and the image that `cargo xtask board
brain-pulsed` built in the board's memory. It loads nothing, and has U-Boot write nothing:

1. It types nothing unless the meter's first report has steady pulses 45 to 56 µs apart, which is a
   tenth either way of what `board-pulses` left on the board.
2. It starts the image. By the brain's screen it waits until someone lies on the pretend table, and
   says that every tool is clean, so that the next key begins a run.
3. It reads what the meter told meanwhile. The pulses are to have ended, and none may come after
   that. Three reports more, 2.4 seconds, are to have none either.
4. It sends the key that begins a run. The meter tells when the pulses began, as a least and a most
   after the key was sent.
5. It reads reports until three have been wholly at the last rate. Each is to be wholly at one of
   the four rates, in their order, or at none where a rate changes, for two reports in a row at the
   most. A report that is at no rate may have three stretches without two pulses, and the first
   report after it that is wholly at a rate is then to be at the next one; no other report may have
   such a stretch. Each rate is to be wholly there for three reports, and from its first report to
   the first that is wholly at the next there may be seven at the most.
6. It sends the key that stops the run. The meter tells when the pulses ended, as a least and a most
   after that key, and what its pin read in the three reports after, which are to have no pulse.

What a time between two pulses may be at each rate is worked out from what the meter found before
the image was started: a microsecond more either way for what the meter cannot tell, times one count
more than the number written over 2,501, and a microsecond more either way again. With 50 to 51 µs
found, that is 978 to 1,041, 194 to 209, 48 to 53 and 18 to 22 µs. From U-Boot's prompt the board
gave 1,010 to 1,011, 201 to 203, 50 to 51 and 20 to 21 (`measured`, the same record;
`a_report_is_at_a_rate_if_all_its_times_are_what_that_rate_gives`).

A run is refused, and says which, if the pulses that were left on go on once the image is started,
if any comes before the key, if none comes after it, if the rates are not the four in their order,
if one is not wholly there for three reports or is held for more than seven, if the pulses end with
the run on, if they stand still and go on at the rate they were at, if the run is over by itself, or
if the pulses go on or come again once the run is stopped. Whatever is refused once the image was
started, the tool says last that the brain still runs and that the board is to be reset.

All of that is `tested` on the pretend board (`riscv-computer/xtask/src/tests/pulsed.rs`:
`a_part_of_the_brain_sets_the_pulses_rate_and_they_end_when_the_run_does`,
`nothing_is_started_with_no_pulses_pulses_at_another_rate_or_another_image`,
`a_run_whose_pulses_do_not_end_at_the_start_or_come_before_the_key_is_refused`,
`a_run_whose_pulses_are_not_the_four_rates_from_one_key_to_the_other_is_refused`,
`a_brain_that_is_slow_to_start_and_a_first_rate_that_comes_late_are_told_as_they_are`,
`the_pulses_began_between_the_last_stretch_without_two_and_the_first_with_two`,
`pulses_are_as_they_were_left_if_they_are_steady_and_that_far_apart`,
`the_pin_is_told_as_every_report_found_it` and
`what_is_said_of_pulses_that_a_part_of_the_brain_set`). On it the brain's own four parts take their
turns, and the pretend table part sets the pretend block through the brain's own driver. What that
part does with the driver is written there a second time, from a reading of the brain's program. The
program itself is built for seL4 on both of the board's kernels, under its policy
(`the_brain_is_built_for_the_board_under_the_board_s_policy`), and what its table part does in this
role ran on the board twice: in step 3's run, on the kernel that prints, and in this trial's own, on
the one that does not (below). The tests hold the tool's least and most after each key to the
pretend's own record, to the number. What they do not notice, by changes made to the tool one at a
time: the order of the look at the clock, the key and the meter's beginning again at each of the two
keys, since the pretend's time stands still between them; how long the board's line is to be quiet;
and a pin that is read in the first of three reports alone, since the pretend's pin reads the same
in all three.

**What writing it showed.** The tool's first tests found it refusing two wrong runs for the wrong
reason, by the brain's screen: a part that ended its pulses with the run on was told as a run that
was over by itself, and a run that the pretend stopped by itself as pulses that went on after the
key that stops one. The tool looked at the board's line once for each of the meter's reports, a look
takes one read of the port's, and a brain with a run on writes more than that in the time. So the
screen it judged by fell seconds behind the brain. It now asks whether a run is on only once the
line has given all it has: it listens until fifty listens in a row have brought nothing, which is 50
ms at the bench (the fourth test above, with a part that ends its pulses with the run on, and a run
that the pretend stops by itself).

**What the boards showed of the rates,** in one run on 2027-01-02, with the brain on the kernel that
does not print (`measured`, record `2027-01-02-vf2-pico2w-rates`; lab log 184 to 191):

- **The part had the block stand still.** The pulses that `board-pulses` left on went on through the
  first two of the meter's reports while the image was started. Then they ended: for 2.4 s more none
  came, and the meter's pin read low.
- **A key began them.** The pulses began 0 to 15 ms after the key that begins a run was sent.
- **The four rates came in their order**: 1,010 to 1,011 µs, 201 to 203, 50 to 51 and 20 to 21,
  which are the times that U-Boot's writes gave. Three reports were at no one rate, where the rate
  changed, and two stretches of theirs were without two pulses. Once the pulses had begun, no
  other stretch was.
- **A key ended them.** The pulses ended 8 to 27 ms after the key that stops the run was sent. In
  three reports after that, and in twelve more, the pin did not rise, and read low.

That is one run. No count was taken in it: step 3's trial does that, on the kernel that prints.

**What this trial can't show:**

- How long a rate was held, but to one of the meter's reports. On the Pico a report took 800 ms
  (`measured`, the same record: 250 reports in 200,062 ms). A rate that is held for less than four
  seconds is refused only if it is not wholly there for three reports.
- Whether a pulse was lost or added where a rate was changed. This trial times pulses and does not
  count them: step 3's does.
- A pause in the pulses that lies across the end of one of the meter's stretches and holds no
  stretch whole, as one of less than 16 ms may. What falls between two stretches is not timed
  (`what_falls_between_two_stretches_is_not_timed`). So the some 12 ms at a change of rate may be in
  no report, and so may a pause of that length within a rate. One of 24 ms within a rate is refused
  once a report has been wholly at that rate
  (`a_run_whose_pulses_are_not_the_four_rates_from_one_key_to_the_other_is_refused`). Before that,
  in the reports where the rate changes, it is taken for the change: the tool asks only that the
  first report that is wholly at a rate, after one with a stretch without two pulses, be at the next
  rate (`by`, in `riscv-computer/xtask/src/pulsed.rs`).
- The key's way in apart from the part's own time. The least and most after each key hold both.
- That a partition's writes do what U-Boot's did, on the pretend board: its block takes both alike.
  On the boards the part's writes gave the times that U-Boot's gave, at each of the four rates
  (above).
- What the pin does while the block stands still. The tool tells what the meter read, high or low,
  and holds it to nothing. Something drives the pin then: the pulse measurement set it to drive
  always, whatever the block says of its output (`board-pulses`, the pin's byte in the word at
  0x1304003c), and no part of the brain has that word. The maker's driver names the block's
  registers and the nine bits of its control as the specification of an open design names them, the
  OpenCores PTC core, and by that design's own file a block that is stopped leaves its output as it
  was, high or low by where in a pulse the stop fell, and one that is started again from a stop that
  left it high gives no rise in its first pulse (`ptc_spec.pdf` and `rtl/verilog/ptc_top.v`, in the
  copy at `freecores/ptc` on GitHub, ab84924, read 2027-01-02; nothing is taken from them). Whether
  the chip's block is that design inside is `unknown`. Step 3's driver goes by that file: it has the
  pin low whenever the block stands still. In its run on the boards the meter's pin read low while
  the block stood still, before the run and after it, and the two counts were the same (`measured`,
  record `2027-01-02-vf2-pico2w-counted`). In step 2's own run it read low then too (record
  `2027-01-02-vf2-pico2w-rates`).
- A line that gives late what the brain wrote. The pretend's line gives it at once, so no test
  notices a tool that waits less for the line to go quiet than this one does, and how long this
  lab's serial adapter holds back what the board sent was not measured. The tool goes by the screen
  for one thing: whether a run is on when its pulses end, and before the key that stops it.
- A guard's say over the pulses. Here the table part is believed, and the guard can end no pulse but
  by what step 1 tries.
- How near a rate is to the one that was asked for, but to a thirtieth at the slowest and a tenth at
  the fastest. With 50 to 51 µs found beforehand the tool takes any time from 978 to 1,041 µs for
  the first rate, and from 18 to 22 for the last, as above. It tells what it found at each.
- How long the pin is high in a pulse. The meter times from one pulse to the next.
- A motor. There is no ramp, no pin for its direction and none that switches its driver on.

**What already exists.** For the block, the maker's driver above, in C. One search for a driver of
it in Rust, for seL4 or for its driver framework, gave none (2027-01-02; none of its results was
opened). By that search's summaries there are two things near it: a newer driver for Linux, in C,
that names the block as an OpenCores design which StarFive's chips use, and a layer for pulse
drivers in Rust in Linux, with a driver for another maker's chip.

**Step 3: how many pulses went out. The meter's half**, written 2027-01-02 and `tested` on a made-up
pin. It ran on the Pico that day, in step 3's run (`measured`, record
`2027-01-02-vf2-pico2w-counted`). To say whether the brain's count of its own pulses is right,
something else has to count them, and the meter did not: between two stretches it looks after its
USB, and a pulse that came then was not seen ("What it can't show", above). Now the meter's chip
counts them by itself:

- **The chip's own counter.** GP5 is the second pin of one of the RP2350's pulse blocks, and one of
  such a block's modes is "Count once with each rising edge detected on the B pin", in which "the B
  pin becomes an input" (RP2350 datasheet, build-date 2026-11-19, 12.5.2.5, read 2027-01-02). The
  program sets the block to that, gives it the pin, sets the pin's own switch never to drive, and
  begins the count, in that order (`pico/pulse-meter/src/main.rs`, held word for word by
  `the_pulse_meter_has_no_radio_in_it`). The switch is set after the pin is given, because the
  chip's library sets it back when it gives a pin to a block (`rp235x-hal` 0.4.0, `src/gpio/pin.rs`,
  `set_function`, read that day). The pin's level is read as before, for the times.
- **A count that does not go round.** The chip's count is of 16 bits. The meter asks for it each
  turn and adds what came since (`the_chip_s_count_may_go_round`: 150,000 rises are told as that
  many). At the fastest rate here, some 50,000 pulses a second, the chip's count goes round in 1.3
  s. A turn watches the pin for 8 ms, and how long the USB takes between two is not measured.
- **What a report tells.** Each report's line ends with how many times the pin rose from when the
  meter first told its name to that report's end, watched or not
  (`every_rise_is_counted_watched_or_not`: of forty short pulses, 5 to 12 come while the pin is not
  looked at, and each report says forty). What the computer sends begins the reports again and
  leaves the count as it is (`what_the_computer_sends_leaves_the_count_as_it_is`): how many rises
  there were between two reports is what the later one has more. The meter's first line now says
  `tentzhen pulse meter 2`, and the build tool writes nothing with the meter that did not count
  (`with_no_pulses_nothing_is_written`). `cargo xtask pulse-watch` prints how many there were from
  the end of its first report to the end of its last.

**What the count can't show, and what no test here sees:**

- That the chip counts as its datasheet says, and that the pin still reads once it is the block's.
  No test sees either. In the program's first run on the Pico, in each of 264 reports with pulses
  on, the count was 4 to 9 more than the times between two pulses and one more for each stretch,
  which are rises that fell between two stretches, and never fewer; and the pin's level was told at
  each report's end (`measured`, record `2027-01-02-vf2-pico2w-counted`, `meter_count`).
- A pulse from noise. The count is of what the chip's pin takes for a rise. The datasheet asks that
  what is counted be high, and low, for longer than one period of the chip's system clock each,
  which the chip's library sets to 150 MHz (`rp235x-hal` 0.4.0, `PLL_SYS_150MHZ`). By the numbers
  the brain writes, a pulse at the fastest rate here is low for half of its 20 µs and high for the
  rest; how long the pin is high was not measured.
- When a report ends, to the moment. So a trial that is to count all of a run's pulses takes one
  report from before the run and one from after it, both with the pin still.
- A pulse that comes while the meter is away, in the build tool's tests. Their pretend board counts
  the rises that its meter's looks found. Its time goes on between two looks only while its table
  part writes or reads the block, a tenth of a microsecond for each. So they show that the tool
  reads the count (`pulses_that_go_on_are_watched_report_by_report`), and not that the chip's
  counter misses none.

**What already exists.** The counter is the chip's own, through its library's mode for it
(`rp235x-hal` 0.4.0, `pwm`, `CountRisingEdge`). Nothing else was looked for: the measurement's own
search is above.

**Step 3: the brain's half**, written 2027-01-02, and `tested` against a model of the block and on
the pretend board. It ran on the boards once, that day ("What the boards showed", below). The block
counts no pulses. What it has is its count, which says how far into a pulse it is. The table part
makes a count of pulses out of that and its own clock (`riscv-computer/jh7110-pulses`, and the table
part in `riscv-computer/brain/src/main.rs`):

- **Every pulse is whole.** To end the pulses, or to change their rate, the driver writes the count
  at which the pin goes high to one that the block never comes to, and leaves the block counting:
  the pulse that is out goes to its end, and no other begins. The block is made to stand still at a
  later turn, and only then is another rate begun
  (`pulses_end_whole_and_the_block_stands_still_a_pulse_later`,
  `a_change_of_rate_has_a_gap_and_the_count_is_of_both`). Before its first turn the part has the
  block count once with its pin to go low at once and high never, so that the pin is low whatever
  went before (`the_block_is_made_to_stand_still_with_its_pin_low_first`). What the pin does at each
  of the two numbers is from the open design's file (step 2, "What this trial can't show"). In one
  run on the chip the pin read low while the block stood still, and the two counts were the same
  ("What the boards showed", below).
- **The count.** The part reads the block's count, with its own clock read before and after. The
  clock says how many of the block's counts can have gone by since the rate began, to within a few.
  If one number alone among those leaves the count that was read, that many went by, and so the pin
  went high so many times (`the_count_is_the_pin_s_own_wherever_in_a_pulse_the_pulses_end`,
  `the_count_is_the_pin_s_own_for_a_part_that_takes_no_time`,
  `the_pin_goes_high_a_count_after_the_first_half_of_each_pulse`). It looks before the write that
  ends the pulses and after it, and puts the write off while the count is just short of where the
  pin goes high. A part that is held up between its looks, or as it begins a rate, tells a least and
  a most (`a_part_that_is_held_up_as_it_ends_the_pulses_tells_a_least_and_a_most`,
  `a_part_that_is_held_up_as_it_begins_a_rate_tells_a_least_and_a_most`). A count that the block
  cannot have come to is told as not known
  (`a_count_that_the_block_cannot_have_come_to_is_told_as_not_known`).
- **The block's clock** is taken to be 49.5 MHz by the part's clock, which is the chip's timer of 24
  MHz: 33 sixteenths of it. By the Pico's crystal the block's was 49,499,111 Hz (`measured`, record
  `2027-01-02-vf2-pico2w-pulses`). Whether the two are made from one crystal, so that the number is
  theirs exactly, is `unknown`. A look in which no number leaves the count that was read, with time
  enough for one alone, says that it is not: from then on the part tells that it does not know its
  count. A clock that is out by whole pulses at that look is not found
  (`a_clock_that_is_not_what_the_part_was_told_is_found_unless_it_is_out_by_whole_pulses`).
- **How the count is told.** On the kernel that prints, the part sends one byte each turn through
  the kernel's console while no pulses are wanted and the block stands still: how many pulses went
  out since its first turn, as a least and how much more the most is. Each byte has its highest bit
  set (`a_count_is_told_a_byte_at_a_time_and_read_back_among_text`,
  `a_count_that_is_told_otherwise_is_refused`). The build tool takes those bytes out of the
  screen's, whose terminal takes no byte of that kind (`Terminal::take`, in
  `riscv-computer/xtask/src/brain.rs`). On the proved kernel, which prints nothing, the count is
  told to nobody. A table would have it go to the guard, and that is not written.

**Its trial** is `cargo xtask board-counted`: `board-pulsed` with the image that `cargo xtask
board-debug brain-pulsed` built. It does what that trial does, and besides:

1. Before the key that begins a run, the part is to have told that no pulse went out since it had
   the block stand still. If it told anything else, or nothing, no key is sent.
2. Once the pulses have ended and three reports more have none, what the part told last is held to
   how many times the meter's pin rose from the meter's last report before that key to its last
   report of all. If the part told one number and the meter counted as many, both are printed as the
   same. If it told a least and a most with the meter's count within them, both are printed, and
   that the part was held up. Anything else is refused, with both.

That is `tested` on the pretend board (`riscv-computer/xtask/src/tests/pulsed.rs`). With the brain's
own driver in the pretend table part, what the part tells is the number that the meter counted,
which is the pretend's own from the write that began the first rate to the last write of all, more
than 104,000 (`the_brain_tells_how_many_pulses_went_out_and_the_meter_counted_as_many`). A part that
tells nothing before the key, or one pulse; and one that tells one more or one fewer once the pulses
have ended, that it does not know, or nothing, is refused and said as it is; one that tells two
under and two over is told as that
(`a_count_that_is_not_the_meter_s_is_said_and_one_that_holds_it_is_told_as_it_is`).

**What the boards showed,** in one run on 2027-01-02, with the brain on the kernel that prints
(`measured`, record `2027-01-02-vf2-pico2w-counted`; lab log 158 to 165):

- **The two counts were the same.** The table part told that 264,635 pulses went out, as one number
  and not as a least and a most. The meter's pin rose 264,635 times from the meter's last report
  before the key that begins a run to its last report of all. Before that key the part had told that
  none went out.
- **The pin was low while the block stood still.** The pulses that `board-pulses` had left on went
  on while the image was started, and ended when the table part had the block stand still: for 2.4 s
  no pulse came, and the meter's pin read low. It read low again in the three reports after the run.
- **The four rates were as from U-Boot's prompt.** Each time between two pulses was 1,010 to 1,011,
  201 to 203, 50 to 51 and 20 to 21 µs. The pulses began 6 to 18 ms after the key that begins a run
  was sent, and ended 16 to 36 ms after the key that stops it.
- **The changes of rate.** Three reports were at no one rate, and two stretches of theirs were
  without two pulses. No other stretch of the run was, once the pulses had begun.
- **The count's bytes.** The part told its two counts in 14 bytes, and the build tool refused no
  byte of those or of the screen's.

That is one run. It had no part that was held up, so no least and most was told; it was not on the
kernel that does not print; and nothing on the bench says which count would be wrong if the two
differed. What else was not tried is in the record (`not_tried`).

**What it can't show, and what no test here sees:**

- Anything of the chip. That the block's count reads back, whole, while it runs: the maker's driver
  writes that register and never reads it, and that it reads at all is from the open design's file.
  That the pin does at the two numbers what that file has. That a partition's writes do what
  U-Boot's did. No test sees those. One run on the boards bears on them: above.
- The kernel a table would run. The count is told on the kernel that prints, which is not the proved
  one. How long a byte through that kernel's console holds the brain's parts up was not measured.
- Two writers on one port. The screen's bytes go out by the panel's own driver of the port and the
  count's by the kernel. Whether one can lose a byte of the other's was not looked into. A lost byte
  of a count is a count that is refused, or another number. In the one run none was refused, and the
  count that was read was the meter's.
- A block that does otherwise than the model. The pretend board's block and the driver's model are
  written from one reading of the open design's file, and the pretend's clock is exact. So the
  trial's tests show that the tool holds the two counts together, and the driver's that its sums are
  right by that reading.
- A wide least and most. The trial refuses none, however far apart the two are: it prints them.
- Which count is wrong, when they differ. A rise that the meter took from noise and a pulse that the
  part did not count give the same two numbers.
- What the part in the brain's program does. As in step 2, the pretend table part is written a
  second time from a reading of it; the program is built for both of the board's kernels, and its
  new lines have run once, on the board, on the kernel that prints.

**What already exists.** The maker's driver, which counts nothing. No other way of counting this
block's pulses was searched for.

**Step 4: what the pin does before the brain runs**, written 2027-01-02, and `tested` on reports
made by hand and on the pretend board. Its run was made on the boards that day, once ("What the
boards showed of the pin", below). A motor's driver takes each rise of its step pin for a step. So
what matters of a pin, from the board's reset until the brain's first turn, is whether it rises and
at what level it stands, and the meter tells both: its chip counts every rise, and each report has
what the pin read at its end.

- **The tool** is `cargo xtask pin-watch`, with the meter's port and a number of seconds
  (`riscv-computer/xtask/src/pin.rs`). It takes the meter's reports for so long, whether pulses come
  or not, and prints what the pin did: the reports, one after another, in which it did not rise and
  read the same at their ends are one line, and those in which it rose are one, with how many times
  (`what_a_pin_did_is_told_span_by_span`). The meter's first report is what the others are counted
  from, and what the pin did in it is not told. On the pretend board a pin that nothing has set does
  not rise and reads high, and one with pulses on it is one line with all of its rises
  (`a_pin_that_nothing_has_set_does_not_rise_and_reads_high`,
  `a_pin_with_pulses_on_it_is_one_span_of_all_its_rises`). It asks the meter alone.
- **The run it is for** was made once, in another order than was first written here. Each load in it
  needs Jon's word, and the press of the board's reset is his. With the wire from pin 35 on the
  meter, as in the pulse measurement, and the meter's program in the Pico: the firmware is loaded
  and `board-pulses` leaves the chip's pulses on; `pin-watch` is started for some minutes, and sees
  them, so that the watch itself shows the wire on the pin; Jon presses the board's reset; the
  firmware is loaded into the board's memory again and U-Boot comes to its prompt; and a brain's
  image is loaded and started, with no `board-pulses` since the press, so that nothing of ours has
  set the pin since. As first written, the pulses were to be turned on only once the watch had
  ended, after a second reset and load. What a table needs to see there is no rise, from the reset
  on.
- **The part up to U-Boot's prompt, by itself,** 2027-01-02 (`measured`, record
  `2027-01-02-vf2-pico2w-counted`, `pin_before_u_boot`; lab log 160): from the boot ROM's asking for
  a program, through the load of both stages of the firmware, to 18 seconds after U-Boot was at its
  prompt, the pin did not rise in 237 reports, and read high at the end of each. The board was
  already in its boot ROM when the watch began, and the pulses were turned on after it ended. Not in
  it: the press of the reset, and a brain's start with no pulses turned on before. A second, a third
  and a fourth run that day found the same (records `2027-01-02-vf2-pico2w-watchdog-stop`,
  `2027-01-02-vf2-pico2w-watchdog-guard` and `2027-01-02-vf2-pico2w-rates`, `pin_before_u_boot`; lab
  log 168, 177 and 185). The fourth began with a chip that its own watchdog had started again, and
  not its reset button. A fifth is within the run below (lab log 196).
- **What the trials above do to the pin, by their own making.** `board-pulses` sets pin 35 to carry
  the block's output from U-Boot's prompt and leaves the pulses on, and they go on until the brain's
  table part has the block stand still at its first turn. On the board they went on while U-Boot
  took the brain's image and while the brain was started (`measured`, record
  `2027-01-02-vf2-pico2w-pulses`). That is so that the wire and the meter are seen to work before a
  trial counts on them, and a table could not have it. And no part of the brain sets the pin: the
  pulsed brain's policy gives its table part the pulse block's page and no part the pin controller's
  (`riscv-computer/system/brain-pulsed-star64-policy.toml`). So on a table with no controllers
  something else has to switch the pin to the block, and only once the block stands still with its
  pin low: the firmware, or a part of the brain that is given the pin controller's words, in which
  that pin's bytes lie beside those of three other pins (`riscv-computer/xtask/src/pulses.rs`,
  `PIN`). Which is not chosen, and is Jon's to choose.

**What the boards showed of the pin,** in one run on 2027-01-02, with the brain of
`docs/machine-dock.md` on the kernel that does not print, which holds neither the pulse block's page
nor the watchdog's (`measured`, record `2027-01-02-vf2-pico2w-pin-from-reset`; lab log 194 to 205):

- **The wire was on the pin.** In the watch's first 24 reports the pin rose 373,299 times: the
  pulses that `board-pulses` had left on.
- **At the press the pulses ended,** within one report. Of that report's times between two pulses,
  14 were 4 µs or more under the 50 to 51 of the reports before it, and the least was 1 µs. Why
  those came is `unknown`, and what a motor's driver would make of them is not told.
- **From then on the pin did not rise,** in 1,175 reports, 940 s: through the boot ROM's asking, the
  load of both stages of the firmware, the load of the brain's image, its start, a sitting to its
  end, and six minutes more with the brain left running. It read high at the end of each.
- **The reset put the block back.** Before the brain's start, by U-Boot's reads, the pulse block was
  held in reset again. Before the starts of steps 1 and 2, which came after `board-pulses` with no
  reset between, it was out of reset.
- **A second press, with no pulses on.** With that brain left running, the pin did not rise in 187
  reports that had the press among them, and read high at the end of each.
- **The board's line** gave the boot ROM's first line twice at each press, with one of its asks
  between. It gave it once when the chip's own watchdog had started the chip again, in step 1's two
  trials. Why is `unknown`.

That is one run, and each press was seen once.

**What it can't show:**

- Whether a pin that reads high is driven high or is let go. The meter pulls its pin up
  (`pico/pulse-meter/src/main.rs`), and on the pretend board a pin that nothing drives reads high
  for that. What a motor's driver would take such a pin for is not told.
- A press with the pin as a table's would be: switched to a block that stands still, and low. The
  first press came with pulses on, and the second with the block in reset and a pin that nothing of
  ours had set since the first.
- When in a report's 0.8 s the pin did a thing, and a fall that a rise undid within one report but
  by that rise.
- What the pin does while the board's power comes on. With wires between the two boards, the board
  is to have power before the Pico does (`docs/machine-dock.md`, "The trial of the Pico alone",
  "What it needs"), so the meter is not looking then. The run is from the reset button on.
- A rise that is too short for the meter's chip to count (step 3, "What the count can't show").
- Any pin but pin 35, and any firmware but the one that is loaded: what a pin does before the brain
  runs is the firmware's doing as much as the chip's.

**What already exists.** A logic analyser is the usual tool for this, as said of the pulse
measurement above, and the meter is used for the reason given there. Nothing else was looked for.

## The simulation

**A pretend body** that is not still: it has a shape, a softness for each kind of place, a warmth
that heat goes into and leaves slowly, hair, arms that reach back, a breath, a shift now and then, a
cough, and a person who gets up in the middle.

**A judge** that sees the body and trusts nobody. It keeps two lists:

- **harm:** a burn by heat and time, from a tool, the table or the lotion; a bruise by pressure and
  time; a pinch; a drag on dry skin; a blister; a cup pulled off; a tool's edge; a place kept off
  touched; an arm or head struck; hair caught; a person held down after a stop; hands that meet; a
  slip on lotion. One is a failed test. A cup's ordinary mark is counted by itself, and isn't a
  bruise;
- **comfort:** contact lost by surprise, something cold, a jerk, a stroke out of its speed, a depth
  that sags along a stroke, no change in minutes, a rhythm broken, one side left out, an abrupt end.
  These are added up as a score.

**Neither list is about a person.** The comfort score is of the findings above, and not of anyone's
pleasure. "No harm" says that the guard held the lines the judge was given, and most of those are
made up. So the judge's lines come from sources where there are any, are written before the guard's,
and are never copied from it.

**Built so far (2026-12-29),** in `firmware/massage`: the table with its two hands, the person, and
the judge, with no brain yet and none of its rules. A script does each of the thirteen harms and the
judge finds it, and when the same script only nearly does it, the judge finds nothing. Ended at any
moment thrown at it, by a key, the wire, the bulb, a power cut or silence, the table has both hands
off within three seconds and pulls no cup. Six of its sensors, stuck one at a time, each end the run
before a harm. What each of these doesn't show is beside it, in `riscv-computer/dock.toml`, stage 2.

In `firmware/touch`: the map, the account of what each patch has had, and the rules, run against
that table, person and judge. A careful massage, with lotion and strokes from light to 45 N, breaks
no rule. Two hostile apps, one that throws anything and one that looks each turn for the hardest
thing it is let do, harmed nobody: the second one was tried last on 700 people for 12 minutes each,
with `PEOPLE=700` set for the test `a_hostile_app_harms_nobody`. In fourteen searches, five of them
while the rules were being written, it did harm, to six of 96 people, three of 24, one, three, two
and one of 300, one of 24, one of 300, one of 26, one of 24, one of 300, and one of 700 three times,
each time through a hole in the rules or in the table that is now closed and has a test. With one
rule taken away it does harm, for each of the four rules this was tried with.

**The massage app** (2026-12-29), in `firmware/masseur`: the conductor, Long strokes, Warmth,
Lotion, Kneading, Knots and Cups, with both hands. Long strokes makes its lanes from the guard's
map, by the room there is for each press; begins light and slow, goes on to moderate and firm ones
where each place has had enough of lighter ones, and back; lands both hands together, warm and with
2 N; keeps one hand on the person while the other changes its tool; and leaves over a few seconds.
It gives way to every key above, and to a person who may be asleep. An app that is refused all it
asks for three seconds gives the hands to the next one. On 300 pretend people who lie still and
never cough, with the lines of the map just right, tried once with `PEOPLE=300`, not one of its asks
was refused, nobody was harmed, no hand trembled, one hand was on them from the first touch to the
last, and no lotion was left on them to slip on or ran off. 283 of them had room for firm strokes.
Nothing trusts it: twenty-one hostile twins of it do harm with no guard and none with one. Its firm
strokes are the roller's, with lotion or without: a broad pad has too little room for them on most
people (below).

**Warmth** (2026-12-29) comes after the first touch. Both pads grow from 37 to 41 °C over about
fifty seconds and lie with 8 N on one place after another, 6 cm apart at the most, along the back
and back again: 40 seconds at the most at one place each time, and two to four and a half minutes in
all, by how much room the back has. They glide from place to place, so they never leave. "More here"
is as long again at that place. Someone who may be asleep gets 37.5 °C, and after a rest the pads
grow warm anew. The pretend skin under them goes from 33 °C to between 37.5 and 39, and cools again
within minutes. How fast skin warms and cools is *made up*, so this says nothing of a real back. The
table and the lotion are kept at 36 °C by the same app, beside the others.

**Lotion** (2026-12-29) comes after the warmth, and once more at the end to take it off. It waits
until the lotion reads 34 °C, with both hands at rest on the person. Then one hand takes the lotion
pad and gets 2 ml onto it in the air, comes down softly and spreads it along its side with 6 N,
while the other glides along the other side with it, light and dry; and then the other way round,
since the table has one pump. More comes through the pad only where the guard's account says there
is too little. A side gets none while each of its patches still has enough, so begun again it only
tops up. It stops at 20 ml, and the guard at 30. On the same 300 people both sides were slippery all
along afterwards, and it took 43 seconds to 2 minutes 11, and 4 to 16 ml. If the pump gives nothing
it goes on without after five seconds, and if the lotion never gets warm, after three minutes.

**The towels** take it off again after the strokes, wherever the strokes have carried it: a warm one
in each hand, with 8 N, over the way with the most left on it, and then the next. On the 300 it took
half a minute to three minutes, 69 seconds in the middle, and left no slippery patch. If no lotion
went on, they are left out.

**What Lotion showed.** Four things that were wrong, and each has a test now:

- The towel was planned wider than the pad that puts lotion on, and so could not get to all of it on
  many backs. It is as wide as the roller now, 6 cm. That is a size we chose for a pretend table
  (*made up*), so it is a thing to ask of a real one.
- A patch that a towel's rim only grazes is dry by the guard's account, and may not be. For the
  guard that is the safe way to be wrong, since it lets a pad press less on dry skin. So the app
  remembers for itself what its towels were well over.
- A hand that was on the right line glided to its place without a look at what lay between. On one
  of 300 people that was 3 cm where nothing may press. The guard refused it. Now a hand glides only
  where the whole way bears it, in every one of the apps, and lifts over the rest, one hand at a
  time.
- The guard went on counting the lotion on a pad after that pad had been changed for another tool.

**Kneading** (2026-12-29) comes after the strokes. Both hands take the two soft pads. One kneads
along its side, near the spine and then further out where there is room, there and back each time,
while the open pads of the other rest level with it; and then the other way round. At each place the
pads sink in with 10 N, close, lift the skin between them by about 5 mm, turn 15 degrees, one way at
one place and the other way at the next, come down again, let go, and glide half a width on. That is
about six seconds a place. They squeeze with a quarter of what the wheel lets anything press with:
8.75 N if nobody has turned it, 12 N at the most, and half as much for someone who may be asleep. At
the top of a deep breath they hold until it goes out, for three seconds at the most, and then lift.
"More here" is two squeezes more, and at "next", "rest" and "not here" they let go first. On the 300
people it took 1.7 to 6.8 minutes, 4.3 in the middle, and 180 of them had room for the second line.
How hard, how far and how fast are *made up*: three searches found no figure for how hard a hand
squeezes a back. The pretend skin doesn't pull back as it is lifted, so how hard a lift pulls is not
in it.

**What Kneading showed.** Nine things that were wrong, and each has a test now:

- The guard's rule let pads lift skin a little by its own words, and refused their squeeze as soon
  as they did, since a hand that is lifted presses on nobody. Now skin that is held counts as
  touched. That goes for "not here" too, which would have marked only the other hand's place.
- The wheel had no say in how hard the pads squeeze. Now they may squeeze with no more than it says,
  and it is obeyed at once.
- The hostile app had hardly tried the pads, or a hand tilted head to foot: it asked for both at
  once, and that is refused. Asking for each by itself it did harm to one of 300 people, with a cup
  on its edge that slid over firm skin and pressed with more than 10 N for a moment. A hand on its
  edge may not glide now.
- It then struck another. It pressed with 50 N, lifted before that had eased, and the guard, which
  saw a hand that pressed on nobody, brought it down again with more than 40 N still set. The guard
  had a limit for what a lifting hand asks for next, and none for what it presses with. Now a hard
  press eases first.
- And it pinched a third. When someone shifts, the guard has pads that hold skin open just off it
  before they go up, and it took how high the skin is from the map, which is out of date just then.
  So they went up 25 mm with skin in them. Now it goes by the lower of the map and what the hand
  sees under it, for its own moves and for what an app may ask.
- The pretend skin rounded how firm it is to whole newtons for each millimetre, so that for some
  people it was half as firm again on the tops of the shoulders, where it should be a quarter. A
  towel that came there jerked.
- Late in a massage the towels stayed away. The guard's account has lotion soak in fast, which is
  the safe way to be wrong for what it is for, and after the minutes of kneading it took three of 15
  people for dry with 3 ml still on them. Now a patch is dry by what it has against the wettest one.
- Pads that lifted from 4 N left firm skin with a jerk. They lift from 2 N.
- Where the towels go one at a time, the first hand waited for the second as hard as it wiped, so
  that its side got more. It rests now.

**Knots** (2026-12-29) comes after the kneading. One hand takes the small round tip and the other
rests on the other side with a broad pad. The tip goes along its side, near the spine and then
further out where there is room, and at each place, 2.5 cm apart at the most, it lies with 2 N,
presses with 6, which is still light, and eases, in two seconds. From how far it sinks for how much
more force it has how firm the place is. The back also rises and falls with the breath, by more than
the tip sinks, so what the resting hand reads at the same moment is taken away, its height and its
press. Then it goes back to the two places that gave the least beside the ones around them, and to
the top of the shoulder where there is room, and presses each slowly: deeper only as a breath goes
out, eased by 1 N as one comes in, moderate until the guard's account says that the place may have
deep, and then held for three breaths out. After 30 seconds at the latest it eases, over about four.
Then the other hand does the other side.

- **It never says that something is a knot.** Someone with none gets as many presses, and both sides
  get the same number.
- It presses with two fifths of what the wheel lets anything press with, and 14 N at the most, which
  is 28 kPa. Someone who may be asleep gets 10 N at the most.
- **"More here"** in a press is three breaths or 15 seconds longer, four times at the most, with a
  soft shake that comes on over two seconds. Said while the tip feels its way, it is a press there
  and then. Without it nothing shakes: what was read of vibration doesn't agree with itself. In a
  summary of a study of 1986, 110 times a second made muscle less easily hurt, and 30 did not. The
  pretend table has only how strong a shake is, and not how fast.
- The top of the shoulder is pressed and not felt for: it is firmer than the back on every pretend
  person, so the tip can't tell anything by that.
- "Next" eases first. After "not here", "rest" and a shift it goes on as the others do.

On the 300 people it took 4 to 6.3 minutes, 5.3 in the middle. The pretend people have two tight
spots on each side now, thrown anywhere in the broad muscle and near it, 1.15 to 1.4 times as firm
as what is round them. The tip went over one on 452 of the 600 sides, and on each of those a tight
spot was pressed. **That is with gauges that are never wrong.** On 100 people, with each reading of
height off by up to 0.2 mm and each of force by up to 0.2 N, another way each time, it pressed one
on 139 of the 144 sides where it went over one. With 0.5 mm it was 114, and with 1 mm and 0.5 N 82.
So a hand's gauges would have to be about as good as the first of those. How firm the pretend back
is was made up. Whether a hand can find a tight spot on a real back is `unknown`.

**What Knots showed.** Eight things that were wrong, and each has a test now:

- **In the guard:** when someone shifts with skin still in the pads, the guard holds the hand 8 mm
  over them until the pads have opened. Since Kneading it took the lower of the map's height and
  what the hand sees. The map is out of date just then, and one person's back slid higher under the
  hand than the map had it, until the pads pressed beside the spine with 2.5 N. Now it goes by what
  the hand sees, up to 3 cm over the map in case that eye is wrong. The hostile app found it, among
  the people it is always tried on, once the tight spots had changed what it came to do.
- A hand in the air waits for the other to get out of its way, and the other went up to change its
  tool: so for a moment nobody was touched. Now the one in the way goes out of it along the skin,
  with the tool it has, and none waits where the guard has room for both.
- While it looked for the firmest place, the best one so far kept the ones beside it from being
  looked at. So a slightly firm place shut out the knot beside it, on 14 of 144 sides.
- When "not here" changed the line near the spine while the tip was on the far one, what it had felt
  on the near one was kept, though it was of other places. It feels that side from its start now.
- When the sides changed, what was meant for one hand was asked of the other for a turn. The guard
  refused it.
- "More here", said over and over, had no end. It goes on now once a place has had three quarters of
  what the guard would let it have, and after four times as much longer at the latest. With the
  wheel low a press is so light that it counts for nothing.
- With the wheel turned very low the tip pressed with less than counts as a touch, and it began
  again for ever.
- **In the guard and the app:** when the wheel was turned down to its softest, 2.5 N, just as a hand
  was leaving, the app let that hand ease at its own slow pace. The guard refused that and had both
  rest, with 4 N, more than the wheel allows, for about a second. The guard's own rest is no harder
  than the wheel says now, and a hand that is leaving obeys it at once.

**Cups** (2026-12-30) come after the knots, and only where a helper has said yes to them at the
panel. Without that they are left out. Both hands take a cup and put them on at the same height, one
on each side of the spine, and the vents stay open until both lie there. Then they draw alike, by 2
kPa each second, hold, and a minute and a half after they began they let go alike, by 3 kPa each
second. Then on to the next place, 6 cm further at the least, as often as there is room. They pull
with two thirds of what the wheel lets anything press with: 14.7 kPa if nobody has turned it, and 25
at the most, which that review calls light. On the 300 people 225 had room for three pairs, 74 for
two and one for one, and it took 1.9 to 5.2 minutes. How long, how fast and how hard within that are
*made up*.

- **"More here"** holds longer, until the guard's account has 108 seconds of it, which leaves time
  to let go slowly before its two minutes are up. At "next" they let go slowly first. After "rest" a
  place that had its cup for more than ten seconds gets no second one.
- **They come off before someone may be asleep:** with ten seconds left of the five minutes they let
  go by themselves, and with less than forty left they don't begin. So the panel asks a minute
  before, and not only when the time is up.
- A cup that hardly holds after four seconds, as over hair, is given up, and the one beside it lets
  go with it, slowly.
- **They don't slide while they pull,** as is done with cups by hand (18 to 20 kPa, five minutes a
  side, in one protocol, PMC10402958, **re-read** in part). By then the guard's account has the
  lotion soaked in everywhere they go, on each of 24 people looked at, so it would be a cup dragged
  over dry skin. It would need lotion again first.
- **Not in the pretend person:** what the cup's rim presses with. By the areas it is about 2.3 times
  the suction (computed), and it is where a hard cup would hurt. The mark a cup leaves is counted,
  and how long it stays isn't known here.

**What Cups showed.** Eleven things that were wrong, and each has a test now:

- **In the guard:** the wheel had no say in how hard a cup pulls. A cup pulls with a force like any
  other, so it may pull with no more than the wheel says, and is let go of at once when that is
  turned down.
- **In the guard:** a cup that glides on dry skin was judged by its press alone, 2 N, when it may
  hold on with 16 more.
- **In the guard:** a cup may not be tilted while it holds, but one that had been told to let go,
  and still had 3.9 kPa, could be. It went onto its edge and was pulled off. The hostile app found
  it on one of 24 people, once it had been given cups to try: before, it had held one for 84 seconds
  in four hours of touching.
- **In the guard:** once a cup had let go to under 5 kPa the place counted as cupped, and the guard
  refused the rest of the slow let-go as a second cup. So each cup's last 5 kPa went at once.
- **In the guard:** a hand on its edge could still go two millimetres at any speed. Someone coughed
  just then, and the edge pressed with more than 10 N for a moment. The hostile app found that on
  one of 300.
- **In the guard:** a cup that holds could lean 3.5 degrees from the back's slope, like any other
  tool. When someone shifts it is let go of at once, but that takes a third of a second, and their
  back slides on under it. Where it gets steeper to that side the cup was on its edge before it had
  let go, and was pulled off. The hostile app found that on one of 700. Looked for on purpose, with
  a cup leaning 3.3 degrees at places 6 cm apart along the back and 2 cm across it, it was pulled
  off seven of 24 people. It may lean 1 degree now.
- **In the guard:** a hand could lie on its edge with 5 N. A cough adds up to 5.5 N for a moment on
  the firmest pretend person, so it could press with more than 10. The hostile app found that on one
  of 700 as well. It got 4 N then, and since the second look below 2.5.
- The hands slide on by a hair as they stop, and on one of 300 people that took them over to where
  the map has a slope 1.1 degrees steeper. A cup that isn't flat may not draw, and an ask that is
  refused doesn't roll it flat either, so they gave that place up. They roll flat first now.
- With the wheel turned to its softest while they held, or after a moment in which the guard had let
  them go, the cups were asked to draw again where the guard says a place has had its one cup. It
  refused that for a second and a half. They let go slowly now, and go on to the next place.
- When someone said "next" through the light strokes, the strokes that come back later went to
  moderate ones on skin that wasn't ready for them, and the guard refused them for as long as they
  were tried. They are left out now.
- The judge was to count a cup that snaps on or off, and hardly could: a vent takes half a second to
  let the air in, and the judge looked at a fiftieth of one. Only a cup of 14 kPa or more would have
  been counted (computed). It looks at a tenth now, and counts one of 6 kPa and not one of 4. Its
  own test found that, after the massage had passed it.

**The hands go from app to app at rest.** The conductor has them lie light and still for 0.6
seconds, and only then does the next app have them.

**Two things this piece showed.** A resting hand trembled: it was asked to stay where it was last
read, which is a turn old, at a speed, and so went a quarter of a millimetre back and forth some
forty times a second. The guard's own rest asks for no speed, and so does the app's now. The judge
counts trembling, which it had not looked for. And a twin of Warmth that asks for all the heat there
is burns nobody, even with no guard: the machine lets a tool have 45 °C at the most, the pretend
skin gets to 41.5, and by the source's line that is a burn after more than a day.

**On the brain's menu** (2026-12-29), in `firmware/menu`: the table is one more machine to plug in,
and Massage is its app. The guard keeps the rules' session for as long as that table is there, gives
them every reading of the table's own, and sends what they let through or their own move, never an
app's ask as it is. So the whole of it can be worked by keys, as a person and a helper would:

`cargo run -p tentzhen-menu --example play fast`, in a terminal of 80 columns and 33 rows. `fast` is
ten times as fast, since the look takes a minute. `4` plugs the table in and `L` has someone lie
down. `c` says that every tool is clean, `y` that there may be cups, and Enter starts. When the
hands have looked, `,` and `.` move each of the three lines and `k` says that it is right: the last
line on the terminal says where they really are, as a helper would see it. Then `n`, `r`, `g`, `m`
and `x` are not here, rest, go on, more here and next. The capital letters are what the person does:
shift, cough, squeeze the bulb, get up.

On 300 pretend people for ten minutes each, tried once with `PEOPLE=300`, half of them from where
the cups begin, with keys, shifts, coughs, squeezes, plugs and hung parts thrown at it, and every
other person's app a hostile one, nobody was harmed. **Wiring it in showed three gaps in the
rules:** a tool stayed marked clean after it had touched someone, the next person got the last one's
wheel, and a table that had been unplugged for minutes was taken to have the same person on it. The
rules see to all three now. After ten seconds unread (*made up*) nothing touches until the hands
have looked again, and then only lightly until the table has been seen empty.

**Not there yet:** the two hands aren't added up, so where the map lets each press with 60 N,
someone light may have 120 on them; an arm that lies right against the ribs and is lower than they
are there still looks like more of the back; nothing asks for the hard squeeze before a session;
after a cut the hands park on the reset alone, without waiting for a word at the panel; the table's
top isn't warm yet when they lie down, since nothing heats it until the hands have looked; the
hands' lights don't show the lines; the panel's soft question is a line on the screen; nothing asks
what the person would like or whether to start at all; a hand whose pad never gets warm waits in the
air over them until someone stops it, and one whose pads don't open waits on them for the same;
nothing asks where it is tight; no tone calls the helper when a cup stays on, and the panel says
nothing of it; and the panel can't tell whose hand pressed a key, so a helper's counts as a sign
that the person is awake, and anyone's `y` as a helper's yes to cups.

**A cough isn't smooth yet.** With one every 97 seconds a whole massage harmed none of 20 people and
went on to its end. But the back drops from under the hands faster than they follow, so on most of
them contact was lost for a moment, cups snapped and presses jumped
(`a_cough_harms_nobody_and_it_goes_on`).

**A second look** (2026-12-30), by three readers who hadn't built it, each at one part, found what
the look before had passed over:

- **At the panel,** nine things. Enter hit over and over started it and also said yes to a map
  nobody had looked at. Someone who lay down after ten seconds without a plug got the last person's
  tools, wheel and rest. An app that fell silent had the hands let go quickly and not gently. The
  time an app had to do better ran on into the next run. A start pressed while the guard hung began
  when it went on again. Each is closed and has a test.
- **In the claims,** fourteen whose test still passed when the claim was made false, and nine ways
  in which others said more than was tried. The tests are tighter now or the claims narrower. Two of
  them hid something: an app that was refused all it asked didn't give the hands on in time, and a
  hand's eye that read too far was believed.
- **In the guard,** sixteen ways round its rules, each tried on the pretend table. The worst came of
  one thing: the guard judged a hand by what was read and what was asked, and not by what the hand
  was *set* to. One that pressed with 40 N, went up on "not here" and was never eased came down
  somewhere else with 40 N. One that was to ease at no speed never did. One whose place across the
  table was stuck went on over the spine. The guard now reckons for itself what each hand is set to
  and where it should be, from what it was sent.
- **The others in the guard:** a small tip where four of the map's patches meet had four times as
  long as one patch may. "Not here", said just after they had jerked away or a hand had lifted, was
  lost. Dry skin was dragged by whatever went slowly enough, or by pads. A squeeze had no end. A
  weak cup and a weak shake weren't counted. Arms at someone's sides were taken for ribs. A cough
  with a hand on its edge on a shoulder's top, or with a tip gliding onto the ribs, hurt the
  firmest. A shift at a slant pulled a cup off, and with a cough pinched skin in the pads. A gauge
  of the press that was stuck at a likely number let a tip bruise. Lotion ran off one place. Most of
  the tests for them are in `firmware/touch/src/tests/aimed.rs`.
- **After those were closed,** the hostile app was given more to try, such as to ease as slowly as
  it is let, and was run on 700 people. It found two more. A cup may not lift before it has let go,
  and one that pressed with 43 N at someone's side lay on its rim before that when they slid. And a
  wheel turned far down took more than two seconds to be obeyed, where we had said one. A cup
  presses with 10 N at the most now, and a hand eases three times as fast until it is within 5 N of
  what the wheel says.
- **What it cost the massage:** cups pull with 25 kPa at the most where the guard let 30, which they
  did already. After them the moderate strokes are left out where a patch has had nearly all that it
  may, and so is a squeeze.

**A hard stroke needs a narrow tool.** Between the margin beside the spine and the thin edge of the
ribs, a broad pad has room for its full force on both sides on 15 of 200 pretend people, the two
pads on 62, and the roller on 174. So the app has to choose by the room there is.

**Not in it yet:** the person doesn't doze or say anything, has no arms at their sides, and nobody
who is thrown has loose hair or a sore spot. Of the comfort list it counts something cold, contact
lost, a press that jumps, hurry, each side's share and an abrupt end. The others need an app to have
a rhythm or a depth to keep.

**What shows it works:**

| check | how |
|---|---|
| a whole session | with no harm, on many bodies thrown at random, and a comfort score that is written down |
| each sub-app alone, and each handing over to each other | the same |
| a hostile massage app | one that asks for the worst at every moment; one that asks for what is allowed at each moment and harmful added up; one that goes across the spine between two allowed places; one that ignores the wheel. No harm |
| a hostile sub-app | it can't reach a part that isn't its own |
| Stop at every moment | in each part of the session, both hands are off the body in a counted time, cups first |
| the same with no power, and with the power coming back | the same order, and nothing moves until a person says so |
| each part hung, or the brain's power cut | the same |
| each sensor stuck at a value | it lets go |
| the person | dozes, shifts, coughs, reaches back, gets up, squeezes weakly, turns the wheel hard, says "not here" |
| controls | without each of the guard's rules, one at a time, the judge finds the harm that rule is for |

## The order of work

Nothing in it is bought.

1. **The dock's words:** more things, force, and letting go, proved and checked again. Done.
2. **The body and the judge,** before any app, so that the judge isn't written to suit one. Done.
3. **The guard's rules** and the map, with the hostile apps and the controls. Done.
4. **The massage app:** the conductor with Long strokes first, playable in a terminal with the back
   seen from above. Done 2026-12-29, and Warmth, Lotion, Kneading, Knots and, on 2026-12-30, Cups
   after it. That is all six.
5. **On QEMU,** each part in a partition of its own, as `machine-dock.md`'s stage 2 has it. Begun
   2026-12-30: the panel, the guard, the massage app and the table each have one, a key stops the
   table within a round of the schedule, and an app that was taken over does no harm the judge has a
   line for (`machine-dock.md`, "Stage 2 on QEMU, begun"). Each sub-app in a partition of its own is
   not built.

The table's own controllers are planned above ("On the table: its controllers"), and are in no step.

## Not planned here

- **A real hand.** It would begin on foam with a gauge, after the standards for robots that touch
  people have been read, with motors too weak to hurt, a spring in the way, and its own safety plan.
  Each step of that is Jon's to approve.
- **Whether it is a medical device.** An electric massager "for medical purposes" is one in the
  United States (21 CFR 890.5660, as summarised), and how a robot is seen was not found.
- **Treating anything.** It is for pleasure and rest.

## What already exists

Aescape sells time on a table with two robot arms. Depth sensors overhead make a model of the body,
the arms feel force, the tools are warm and shaped on the palm, forearm and elbow, and the person
can change how hard it is (ASME's article and PopSci's review, **re-read** in part). In what was
read there is nothing of lotion or cups, and nothing of what keeps its software from doing harm. A
robot hand kept at 35 °C has stroked backs at a steady 3 N for a study (PMC9919452), and a paper of
2024 plans strokes from a depth camera and controls force (Xu and others, *Complex & Intelligent
Systems*, as summarised). A robot hand of 2024 has a thumb that pinches against its four fingers,
for kneading (arXiv 2412.05940, **re-read** in part, where no force is given for it). The same paper
has a therapist's press on a point, with the palm, at 43 N at the most and 16 on average, with the
hardest part held for three seconds (as summarised). A device that puts cups on a back by itself, of
2022, and a patent for a suction head on a robot's arm came up in searches and were not read. The
search was 30 web searches in English on 2026-12-29 and 30, three of them about kneading, three
about knots and six about cups, and nine in Europe PMC. Patents were seen and not read.

**For the table's controllers** (2027-01-01). Modbus shares a serial line among devices with an
address each, and the chip's makers planned for a host that loads it: their loader "allows RP2350 to
be deployed into the field on multi-device boards without loading firmware" (both above). Rutkowska
asks of a laptop what is asked of the table here: hardware "lacking any persistent storage", with
"no firmware-carrying flash memory chips", and "All the state is to be kept on an external, trusted
device", a stick that the person carries (*State considered harmful*, 2015, read in part). For a
laptop's small controller the same paper wants "a uC without a built-in flash-able memory, one that
expects the firmware for execution to be provided by an external chip". Here the brain is what is
carried. A research quadcopter split its work as this plan does: a mission board on seL4, with an
untrusted Linux beside the parts that matter, and "a microcontroller-based flight computer" that ran
another system, eChronos, with "Code-level properties of the eChronos RTOS proved by model checking"
(Trustworthy Systems' page on SMACCM, read). Of the type-safe language that project wrote parts in,
its authors say that it gives "assurance about robustness and crash-safety" and not "high assurance
of functional correctness" (Klein and others, *Formally Verified Software in the Real World*, 2018,
read in part). A paper on resetting a controller often so that nothing settles in it (FIRED, arXiv
1702.06595) and an article on a robot that loads its programs from a card at each start came up and
were not read. The search was five web searches in English on 2027-01-01. One of them asked for a
robot's controllers loaded from their host at every start, and found none. Patents were not
searched.

## How it was reviewed

By one reader, a model like the author, who was given the page and not the reasoning. It read as a
therapist, as a hostile app, as an engineer at each failure, and against the sources, and came back
with 30 findings. All were taken in some form. Among them: a hard squeeze cut the power that the
cup's gentle release needed; a weak squeeze in pain meant "yes, go on"; the wheel went through the
app, which could ignore it; and a tool could cross the spine between two allowed places. **The page
as it stands now has not been read again,** and nobody who gives massages for a living has seen it.

**The part on the table's controllers, of 2027-01-01, was read once,** by two readers, models like
the author. One was given the section, its sources and the two plans; the other the memory trial's
program, its tests, the two records and the lab log; neither was given the reasoning. Each came back
with 15 findings, and all were taken in some form. Among them: every message of the dock's but the
brain's first question already names its machine; a pin that listens can be made to drive, so the
wiring alone keeps no controller off the shared wire; the ROM's loader wants a speed that the
brain's second port doesn't make; letting go in its order, and a fault's stop, cross controllers
that can't hear each other; with the power kept the ROM does what the last program left it before it
empties anything; and a program that always told the full count passed every test, until one test
held the program's whole text. Left as they were: that the program as built has its stack where the
source says is read by no test, and `docs/sourcing.md` still doesn't know whether picotool's reads
put anything into the chip. **The section as changed has not been read again.** On 2027-01-02 a
question of Jon's found that the part on the loader's speed, which that reading had added, had
looked at one of the chip's six serial ports. It now names the three that may make that speed, and
is as unread as the rest. The loading routine and its stand-in, added that day, were read by their
author alone. Their code was broken on purpose, one change at a time: 51 changes to the routine and
the stand-in's part of it, and 15 to the stand-in's program and what it is built from. A test failed
at each, but for one of the 15, which the build refused before any test ran. That search changes
code that is there. It finds no check that was never written, and nothing that the routine and the
stand-in misread together.

**The part on pulses from the brain's own chip, of 2027-01-02, was read by its author alone.** Its
code was broken on purpose in the same way: 41 changes to the meter's logic, 68 to the build tool's
part, and 15 to the meter's program and what it is built from. A test failed at each, but for one of
the meter's, which changes nothing that a caller sees, and one of the tool's, which the build
refuses. Eight were missed at first: three of the meter's, one of them by a test that ran on without
end, and five of the tool's. Each now has a test, or a pretend board, of its own. The same limits
hold: that search changes code that is there, and the tool and its pretend board are from one
reading of the chip's papers. The tool then ran on the boards once, and went to its end (record
`2027-01-02-vf2-pico2w-pulses`).
