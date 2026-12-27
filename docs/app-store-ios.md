# Parties for iPhone in the App Store

What the release of the iPhone client needs outside of the code: the texts of its page, the answers App Store Connect asks for and what is
still missing. How a build gets there is in [18](architecture/18-ios-client.md), "To TestFlight". Everything here is a **draft**: the owner
enters it, answers the declarations and presses the button.

## 1. What is missing before a review

| What | Why | State |
|---|---|---|
| Reporting content and people, with an answer in good time | Guideline 1.2 | Not in any client or in the server |
| Blocking a person | Guideline 1.2 | Not there. A ban by a moderator is something else: it is not a member's to give |
| A way to filter objectionable material | Guideline 1.2 | Not there. What counts as one on servers others run is to be decided |
| A published contact | Guideline 1.2, and the support URL is required | An address or a page is to be named |
| Deleting an account in the application | Guideline 5.1.1(v), if a member of a party counts as an account. Apple says that accounts made automatically count; it says nothing of a key on the device | Planned in [07](architecture/07-server-management.md) section 11, not built |
| A privacy policy at a public address | Required | None is known in this repository |
| A public party the reviewer can enter, with a join code that does not run out | Guideline 2.1 | Not there |
| The declaration about encryption, and France yes or no | [18](architecture/18-ios-client.md) section 5 | The owner's |
| Pictures for the page | At least one of an iPhone | Section 4 |

The first three touch the protocol, the server and every client. None of this holds up TestFlight with testers of our own. For the first build that goes to
testers from outside Apple may ask for a review.

## 2. The page, in English

| Field | Limit | Text |
|---|---|---|
| Name | 30 characters | Parties |
| Subtitle | 30 characters | Voice rooms for your friends |
| Promotional text | 170 characters | Walk into a voice room, watch a friend's screen and chat, on a server that belongs to one of you. |
| Keywords | 100 bytes | voice,chat,rooms,friends,talk,group,call,screen,stream,watch,gaming,server,private,self-hosted |

**Description** (limit 4000 characters):

> Parties is a place for you and your friends. You see who sits in which room, and you walk in.
>
> There is no account with us, no e-mail address and no phone number. Somebody you know runs the server, and you join with a code.
>
> VOICE ROOMS
> Talk while the phone is locked or while you use another application. Hold it to your ear like a call, or put it on the table and use the loudspeaker.
>
> WATCH TOGETHER
> See the screen or the game a friend shares, with its sound. Turn the phone and it fills the display. Turn your own camera on when you want to be seen.
>
> CHAT
> Messages, pictures and files, replies and reactions.
>
> YOUR KEY IS YOUR ACCOUNT
> It is made on your phone and comes back with a recovery phrase. Keep the phrase: nobody else can give it back to you.
>
> You need a join code from somebody who runs a Parties server, or a server of your own. The server is free and open for everybody to run. Sharing the screen of the phone is not possible yet, and messages do not arrive while Parties is closed.

## 3. The answers

| Question | Draft |
|---|---|
| Category | Social Networking |
| Privacy: does the developer collect data? | By Apple's definition data is collected when the developer or a partner whose code is in the application can reach it for longer than a request takes. Voice, messages and names go to the server the user chose, which is not ours. Apple's page does not name this case, so the answer "Data Not Collected" is the owner's to give |
| The same, with crash reports | The iPhone client sends none today. Once it does, "Crash Data" has to be declared, and `PrivacyInfo.xcprivacy` changed with it |
| The same, with a public party of ours | Then we do keep what is said there in writing. It has to be in the privacy policy, and it may change the answer above |
| Tracking | No |
| Age | Users write to each other without a filter, so the lowest age is not to be expected. The questions are the owner's to answer |

**For the reviewer**, once there is a public party:

> Parties has no accounts of its own. Tap "Join a party", enter the code below and choose any name. You are then a member of our test party.
> Tap a room to talk: iOS asks for the microphone. Voice goes on behind a locked screen while you are in a room, and ends when you leave it.
> Code: (to be filled in)

## 4. The pictures

Apple lists 1206 × 2622 and 1179 × 2556 for the usual iPhone and 1284 × 2778 for the large one: PNG or JPEG without transparency, one to ten for a size. Which
of the sizes suffice is to be read in App Store Connect. Made from the client with the members and texts of a demonstration, never from a real party:

1. a room with people in it; 2. a stream that fills the screen; 3. a chat with a picture; 4. the list of the parties; 5. the choice between ear and loudspeaker.

## 5. What this rests on

Apple's pages, read on 2026-12-27 through a summary, so each limit is to be checked where it is entered: the review guidelines, "Offering account deletion in your app", "App privacy details", and the reference of App Store
Connect for the page, the pictures and TestFlight. Nothing of this was entered anywhere.
