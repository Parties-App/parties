### Telling the administrators of a party about a message or a person, and
### what they do about it.

# The title of the dialog, for a message.
report-message-title = Report this message

# The same for a person.
# $name (String) - the name of the person
report-person-title = Report { $name }

# Over the reasons to choose from, for a message.
report-why-message = What is wrong with it?

# The same for a person.
report-why-person = What is wrong?

# The reasons. One of them is chosen, and the administrators read it beside
# a name.
report-reason-spam = Spam

report-reason-insults = Insults or threats
report-reason-explicit = Sexual or violent content
report-reason-other = Something else

# In place of the text of a message that is only files.
# $count (Number) - how many files
report-files = { $count ->
    [one] One file
   *[other] { $count } files
}

# Over the field for a few words. Nobody has to write any.
report-note = Note, if you like

# In the empty field.
report-note-hint = Anything that helps to understand it

# How long the note is.
# $count (Number) - the characters written
# $most (Number) - how many a note has at most
report-note-count = { $count } of { $most }

# $party (String) - the name of the party
# $name (String) - the name of the person who is reported
report-who-sees = The administrators of { $party } see this report with your name. { $name } is not told.

# The same when the person who is reported owns the party.
# $party (String) - the name of the party
# $name (String) - the name of the person who is reported
report-who-sees-owner = The administrators of { $party } see this report with your name. { $name } owns this party and can see it too.

# A button.
report-send = Send report

# A notice.
report-sent = Report sent.

# Why a report was not taken.
report-refused-many = There are too many reports right now. Try again later.

report-refused-gone = This message is not there any more.

# $name (String) - the name of the person who is reported
report-refused-person-gone = { $name } is not in this party any more.

# The page of the administrators.
reports-title = Reports

# The line under the title.
reports-summary = What members reported, and what was done about it.

# The reports nobody has settled yet. The number stands beside it.
reports-open = Open

# The reports somebody dealt with, or found nothing to do about.
reports-settled = Settled

reports-kept = Settled reports are removed after 30 days.

# The two in one line, over the settled reports on a phone.
reports-settled-phone = Settled, removed after 30 days

reports-loading = Loading reports…
reports-none = No reports
reports-none-hint = When a member reports a message or a person, it appears here.
reports-none-open = Nothing is open.

# A button "Try again" follows.
reports-failed = The reports did not load.

# What a report is about, read aloud by a screen reader.
reports-about-message = A message

reports-about-person = A person

# At the end of a report in the list. Tight.
# $name (String) - who reported
reports-reported-by = Reported by { $name }

# The same for a settled one.
# $name (String) - who settled it
reports-dealt-with-by = Dealt with by { $name }

# The same for one with nothing to do about it.
# $name (String) - who settled it
reports-dismissed-by = Nothing to do, says { $name }

# The heading over one report.
report-one = Report

# Under the name of the person who is reported.
# $date (String) - a day: "14 Mar 2026"
report-member-since = Member since { $date }

report-not-member = Not in this party any more

# The facts of a report, a value beside each. Tight.
report-fact-reason = Reason

report-fact-by = Reported by
report-fact-when = When
report-fact-channel = Channel
report-fact-note = Note

# In place of the name of a channel.
report-channel-hidden = One you cannot see

# Over the text of the message. It may have been changed or deleted since.
report-message-then = The message when it was reported

# A button.
report-go = Go to message

# In place of the buttons for the message.
report-message-deleted = The message was deleted.

# Over the two buttons that settle a report.
# $name (String) - the name of the person who is reported
report-settle-hint = When you are done, settle the report. { $name } is not told.

# The same when the report is about the reader.
report-settle-hint-own = When you are done, settle the report.

# What became of a report: a button, and the word over who settled it.
report-dealt-with = Dealt with

report-dismissed = Nothing to do

# Who settled a report, and when.
# $name (String) - the name of a member
# $when (String) - "Today 19:04"
report-settled-by = { $name }, { $when }

# A notice, when two settle the same report at once.
# $name (String) - who was first
report-already-settled = { $name } has already settled this report.

report-already-settled-unnamed = This report was settled already.
