# Parties for iPhone in the App Store

What the release of the iPhone client needs outside of the code: the texts of its page, the answers App Store Connect asks for and what is
still missing. How a build gets there is in [18](../architecture/18-ios-client.md), "To TestFlight". The page was filled in App Store Connect on
2026-12-28 and sent to review the same day (section 5). The declarations are answered by the owner, and nothing is sent without their word.

## 1. What Apple asks for, and what we do

Decided by the owner on 2026-12-27 (D-54): Parties is for small communities on servers of their own, like TeamSpeak. There is no blocking and no filter of ours; whoever
runs a server decides there. Members can report to them.

| What | Rule | State |
|---|---|---|
| Reporting a message or a person | Guideline 1.2 | Built on 2026-12-27, for iPhone and Android alike: a report goes to the administrators of the server. Not tried on a phone yet |
| Blocking a person, and a filter | Guideline 1.2 | Not done, by the decision above. What stands in their place: a server is entered by invitation alone, its administrators remove and ban, and everybody can turn a person's voice off for themself. **Apple may still insist**: the rule names both, and an answer to the reviewer is in section 3 |
| A published contact | Guideline 1.2, and the support URL is required | `support@parties.app`, named by the owner on 2026-12-27. Mail to it arrives (reported by the owner the same day). It stands in the policy and in the foot of parties.app once the site is deployed again |
| Deleting an account in the application | Guideline 5.1.1(v) | There is no account (D-54). "Leave party" already has a server delete the membership with key, picture and roles, and deleting the application deletes the rest. Apple's page counts accounts that are made automatically and says nothing of a key on the device, so the reviewer is told |
| A privacy policy at a public address | Required | [Written](privacy-policy.md). It goes to parties.app; the plain text for App Store Connect is [privacy-policy.txt](privacy-policy.txt). Online at `https://parties.app/privacy` since 2026-12-27, there without "Reports" until they are released. The page gets its section "Reports" with the release of the server that has them, before the application goes to review. It names the publisher; here `[NAME]` stands in its place, because this repository names no people. No lawyer has read it. What it says of others is read and not tried: Sentry in Frankfurt (the address in the released server), 90 days (Sentry's table), and the rules for data in the USA. It has to change when crash reports go elsewhere, when we begin to keep a log, or when a phone sends reports |
| A server the reviewer can enter | Guideline 2.1 | To be set up on a server of the owner, on a port of its own and with a version that has the reports. Two invitations: a member's and an administrator's, each for more than one use and valid for as long as a review may take |
| The declaration about encryption, and France yes or no | [18](../architecture/18-ios-client.md) section 5 | The owner's |
| Pictures for the page | At least one of an iPhone | Section 4 |

None of this holds up TestFlight with testers of our own. For the first build that goes to testers from outside Apple may ask for a review.

## 2. The page, in English

| Field | Limit | Text |
|---|---|---|
| Name | 30 characters | Parties: Voice & Chat (the owner's choice of 2026-12-28; "Parties" alone is taken in the store). On the phone it stays Parties |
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
| Privacy: does the developer collect data? | By Apple's definition data is collected when the developer or a partner whose code is in the application can reach it for longer than a request takes. Voice, messages and names go to the server the user chose, which is not ours. Apple's page does not name this case, so the answer was the owner's to give: "Data Not Collected", published on 2026-12-28 |
| The same, with crash reports | The iPhone client sends none today. Once it does, "Crash Data" has to be declared, and `PrivacyInfo.xcprivacy` changed with it |
| The same, with a public party of ours | Then we do keep what is said there in writing. It has to be in the privacy policy, and it may change the answer above |
| Tracking | No |
| Age | 13+, the owner's answer of 2026-12-28. "Yes" stands at content of users and at messages, "no" at everything else. From that Apple calculates 4+; it was raised, because the chat has no filter and the privacy policy says that Parties is not for children under 13 |
| Content rights | "No, it does not contain, show, or access third-party content", the owner's answer of 2026-12-28. We put none in; what users send each other is theirs. Apple's guidelines do not name this case |

**The server for the reviewer** is a second one beside the owner's: `review-server.yml`, a stack for Portainer or `docker compose`, with the address and the port as variables. The log of its container
`parties-review-invitations` shows two join codes, of a member and of an administrator, for 50 uses each in 180 days. The server has no owner and needs none. Nothing is
prepared in it: the reviewer gets both codes and tries everything alone (the owner, 2026-12-28). It runs since 2026-12-28, now with the server of 2.0.0-beta.6. Both codes were tried
from outside with `partiesctl`: they let in, and the one of the administrator gives the role "Reviewer", with which a member was removed. Reports need a server of 2.0.0-beta.6 or later, and a stack
set up anew needs one later than 2.0.0-beta.6. One thing came up:

- A code grants a role only while the member who made it could give it. The first code of the administrator let in and gave nothing; the stack now makes its own member an Admin and the code for a role below.

The address and the codes go into App Store Connect only, never into the repository.

**For the reviewer**: the field "Notes" (limit 4000 characters), entered with the two codes on 2026-12-28. The owner asked on 2026-12-28 that it says how to make an identity, where to connect and how to invite a second user.
The names of the buttons are those of the English texts in `l10n/`; the way was read in the code, and the owner walked it on an iPhone with build 3 on 2026-12-28
and told that all of it works. TestFlight has the same text for its own review ("Test Information").

> Parties is a client for private servers, like TeamSpeak. Each community runs its own server and invites its members. We run no public service. There is no directory of servers and no way to find strangers.
>
> For this review we run a server of our own, "Parties Demo". It is online all the time. No user name or password is needed.
>
> 1. CREATE AN IDENTITY
> Open Parties, type any name and tap "Continue". The app makes a key on the device; there is no sign-up. It then shows a recovery phrase of 12 words: tap "I wrote it down", then "Continue".
>
> 2. CONNECT TO OUR SERVER
> There are two join codes, so that you can see both sides:
> Administrator: (code)
> Member: (code)
> On the tab "Parties" tap "Join with a code", paste a code and tap "Join". The code contains the address of the server. With two devices use one code on each. With one device use the administrator's: it can do everything a member can, and moderation.
>
> 3. INVITE A SECOND USER YOURSELF
> Open "Parties Demo", tap the button with three dots at the top, then "Create a join code", "Create code" and "Copy code". This code lets one new person in, once. Send it to another device, create an identity there as in step 1 and join as in step 2.
>
> 4. TRY IT
> Voice: on both devices tap the voice room "General". iOS asks for the microphone. You hear each other; keep the devices apart or use headphones to avoid an echo. Voice goes on behind a locked screen while you are in a room, and ends when you leave it. This is why the app uses the background modes for audio and VoIP.
> Chat: tap the text channel "general" and write a message.
>
> USER-GENERATED CONTENT (guideline 1.2)
> Report: hold a message, or tap a person, and choose "Report". To try it, write a message on one device and report it on the other: nobody can report themself. Administrators find it under the button with three dots, "Reports". There they can delete the message, remove the person ("Kick") or ban them ("Ban"). Any member can silence a person for themself: tap the person and choose "Mute for me". A server can be entered by invitation only.
>
> ACCOUNTS (guideline 5.1.1)
> Parties has no accounts. The key stays on the device and is never registered with us. "Leave party", under the button with three dots, deletes the membership from the server, with key, picture and roles. Deleting the app deletes its data; iOS may keep the entry with the key in the keychain of the device.
>
> Questions: support@parties.app

What it says of reports is true of a build that has them, and of a server that takes them: with an older server there is no "Report".

## 4. The pictures

Five, designed in `design/store-pictures.mazok` in the pixels of the store: "Hang out on your own server.", "Otto is live. You see every scratch.", "Nobody has to call anybody.",
"The chat keeps the evidence." and "One code, and you are in." The screens in them are the client's own, drawn by the example `phone_shell` at three pixels to one; people, texts and the game are those
of the website and made up. The phone, its clock and its battery are drawn.

Apple asks for 1206 × 2622 or 1179 × 2556 (the usual iPhone) and for one of the large sizes, 1320 × 2868 among them: PNG or JPEG without transparency, one to ten for a size. The design is
1320 × 2868; the other size is the same picture made smaller. The files themselves are not in the repository. The design has to be drawn anew when these screens change.

## 5. What App Store Connect has

**Version 2.0.0 with build 3 was sent to App Review on 2026-12-28**, on the word of the owner and after the section "Reports" of the policy was online. App Store Connect says up to 48 hours; no answer yet. Entered: the name "Parties: Voice & Chat" (the owner's choice; "Parties" alone is taken), subtitle, promotional text, description, keywords, support and marketing address (`https://parties.app`), version 2.0.0,
copyright, category, the five pictures of 1206 × 2622 (the store uses them for every iPhone), the address of the policy, the price 0, and the release right after the approval (the owner's choice).

- **Countries:** 173. Mainland China is left out, where Apple asks for a security assessment and a declaration about generated content. France is left out until its declaration about encryption is
  accepted; the owner wants both: the release without France, and the declaration started at once (2026-12-28). A private person files it online with the ANSSI (`demarche.numerique.gouv.fr`, "Déclaration
  relative à un moyen de cryptologie"), with a commercial brochure, a technical one and a signed statement; its notice names an attestation at the end, and no time. **Filed on 2026-12-28** for version 2.0.0 under the
  name of the store, with 23 December 2026, the day of the first beta, as the date of release; no answer yet. The attestation goes to App Store Connect, and only then is France switched on.
- **Macs:** not available there, because the application for macOS is on our website only.
- **Digital Services Act of the EU:** the owner answered on 2026-12-28 whether the account is a trader; App Store Connect shows it as active for
  27 countries.
- **TestFlight:** build 3 is with the internal testers, and since 2026-12-28 in the beta review for the external group, which has a public link. Six testers of that group, whom App Store Connect
  does not name, have version 0.1; the description for testers says that 2.0 does not work with servers of 0.1 and that a new identity is made.
- **Seller:** the store shows the legal name of the membership, which is out of date. The owner asked Apple on 2026-12-28 to change it, with the address; no answer yet. Once it is changed, compare the
  name in the policy and the copyright.
- **Build and encryption:** build 3 (of 90a3f3df) is chosen. For it the owner
  had the question about encryption answered: standard algorithms in addition to those of the system, and not distributed in France. With France switched on the answer changes.

## 6. What this rests on

Apple's pages, read on 2026-12-27 through a summary, so each limit is to be checked where it is entered: the review guidelines, "Offering account deletion in your app", "App privacy details", and the reference of App Store
Connect for the page, the pictures and TestFlight. The limits of the fields in section 2 are those App Store Connect counted on 2026-12-28.
