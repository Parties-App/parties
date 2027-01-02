plugin-name = Poker
plugin-summary = Texas hold'em for two to nine, with chips that are worth nothing.

setting-stack = Chips everybody sits down with
setting-stack-hint = A change counts for whoever buys in after it.
setting-blinds = Blinds
setting-blinds-hint = The big blind as a part of the chips everybody sits down with, about so much. The small one is half of it, in whole chips.
blinds-200 = Low: about 1/200, long games
blinds-100 = Usual: about 1/100
blinds-50 = High: about 1/50
blinds-20 = Very high: about 1/20, short games
setting-blinds-grow = Blinds grow
setting-blinds-grow-hint = Time in which nobody can play does not count.
grow-off = Never
grow-10 = Every 10 minutes
grow-15 = Every 15 minutes
grow-20 = Every 20 minutes
grow-30 = Every 30 minutes
setting-time-to-act = Seconds to act
setting-time-to-act-hint = Whoever does nothing in this time checks, or folds when there is something to call.
setting-buy-in-again = Buy in again
setting-buy-in-again-hint = Whoever has no chips left can get new ones. The balance of the session counts them.

# The line under the channel.
line-to-play = { $players } at the table, { $next } to play
line-between = { $players } at the table
line-waiting = Waiting for players
line-empty = No one has sat down

# The page. What is shown of who sits at the table.
who = { $who }
# What a seat is called: all that can be seen of it.
seat = { $who }, { $count ->
    [one] { $chips } chip
   *[other] { $chips } chips
}{ $bets ->
    [0] {""}
   *[other] , bet { $bet }
}{ $dealer ->
    [yes] , dealer
   *[no] {""}
}{ $state ->
    [next] , next
    [folded] , folded
    [all-in] , all in
    [away] , away
    [won] , won { $won }
   *[plays] {""}
}
seat-folded = Folded
# Where there is no room for all figures: 12.3k, 1.2m.
thousands = { $chips }k
millions = { $chips }m
seat-all-in = All in
seat-away = Away
seat-no-chips = No chips
# The same with the time their seat is kept beside it: as short as can be.
seat-out = Out
seat-free = Free
sit-down = Sit down
sit-down-at = Sit down on seat { $seat }
pot = Pot
pot-of = Pot, { $chips }
your-turn = Your turn

# What one does in a turn.
fold = Fold
check = Check
call = Call { $chips }
raise = Raise
raise-to = Raise to
raise-to-chips = Raise to { $chips }
least = Least
half = Half
half-the-pot = Half the pot
all-in = All in
all-in-with = All in with { $chips }
cancel = Cancel

# What the bar says when it is not one's turn: a line, and one below it.
table-open = The table is open.
table-open-more = Two people are enough to start. Everybody gets { $chips } play chips; they are worth nothing.
you-are-first = You are the first.
you-are-first-more = The game starts when somebody sits down with you.
you-watch = You are watching.
seats-free = { $seats ->
    [one] One seat is free.
    [2] Two seats are free.
    [3] Three seats are free.
    [4] Four seats are free.
    [5] Five seats are free.
    [6] Six seats are free.
    [7] Seven seats are free.
    [8] Eight seats are free.
   *[other] { $seats } seats are free.
} Whoever sits down plays from the next hand on.
no-seat-free = All nine seats are taken.
session-full = { $people } people have played in this session, and it counts no more. You can stay and watch.
seats-for-chips = The seats that are free are for those who have chips. You can stay and watch.
is-next = { $who } is next.
lost-connection = { $who } lost the connection. The seat and its chips are kept for { $time }.
you-are-all-in = You are all in.
all-in-last = { $who } has { $time } to call with the last { $chips }, or to fold. Then the cards decide.
all-in-call = { $who } has { $time } to call { $chips }, or to fold. Then the cards decide.
all-in-check = { $who } has { $time } to check or to bet. Then the cards decide.
cards-decide = The cards decide.
you-win = You win { $chips }.
wins = { $who } wins { $chips }.
two-win = { $who } wins { $chips }, { $other } wins { $its }.
many-win = { $count ->
    [one] One player wins.
   *[other] { $count } players win a part of the pot.
}
won-with = { hand }.
won-with-next = { hand }. The next hand starts in { $time }.
all-folded = Everybody else folded.
all-folded-next = Everybody else folded. The next hand starts in { $time }.
broken-off = The hand was given up.
broken-off-more = Everybody has the chips they came with.
next-hand-in = The next hand starts in { $time }.
waiting = Waiting for players.
waiting-more = The next hand starts when two people are here and have chips.
you-are-away = You are away.
you-are-away-more = You get no cards until you are back. Your seat and your chips are kept for { $time }.
i-am-here = I am here
you-leave = You are leaving the table.
you-leave-more = Your seat is free when this hand is over. Your chips are kept for the session.
out-of-chips = You are out of chips.
buy-in-again = Buy in again for { $chips }. The balance of the session counts it. Your seat is kept for { $time }.
buy-in-again-waits = Buy in again for { $chips }. The balance of the session counts it. Your seat is kept for { $time } once the others play.
no-buy-in = At this table nobody buys in a second time. You can stay and watch. Your seat is kept for { $time }.
no-buy-in-waits = At this table nobody buys in a second time. You can stay and watch. Your seat is kept for { $time } once the others play.
buy-in-for = Buy in for { $chips }
game-over = The game is over.
has-all = { $who } has all the chips. Play again, and everybody at the table gets { $chips }. The balance of the session goes on.
you-have-all = You have all the chips. Play again, and everybody at the table gets { $chips }. The balance of the session goes on.
play-again = Play again
leave-the-table = Leave the table
# The same where there is no room for it.
leave = Leave

# What one pressed, until the table says it.
you-fold = You fold.
you-check = You check.
you-call = You call { $chips }.
you-raise-to = You raise to { $chips }.

# What is read out to those who do not see the page.
heard-turn = { $count ->
    [0] It is your turn. You can check.
   *[other] It is your turn. { $chips } to call.
}

# The session.
session = Session
this-session = This session
close = Close
session-since = Since { $since }, { $hands ->
    [one] { $hands } hand
   *[other] { $hands } hands
}
session-person = { $who }, { $chips }{ $buys ->
    [0] {""}
    [one] {""}
    [2] , bought in twice
   *[other] , bought in { $buys } times
}
bought-in = { $buys ->
    [2] Bought in twice
   *[other] Bought in { $buys } times
}
session-hint = Won and lost so far, without this hand. Whoever buys in next gets { $chips }.
# In place of that, on a page that was opened while the cards decide.
session-when-over = Who won and lost what is told when this hand is over.
blinds = Blinds { $small } and { $big }
# A clock stands beside it.
blinds-next = Then { $small } and { $big }
blinds-wait = Then { $small } and { $big }, after { $time } more of play.
watchers = { $people ->
    [one] { $people } person watches
   *[other] { $people } people watch
}

# Too little room for a table.
more-room = Poker needs more room
more-room-hint = Make the window larger, or stop watching a stream. The page can also fill the screen.

# What one has in the hand. The ranks are those of a card and those of several.
hand = { $hand ->
    [pair] A pair of { ranks-high }
    [two-pairs] Two pairs, { ranks-high } and { ranks-low }
    [three] Three { ranks-high }
    [straight] Straight to the { rank-high }
    [flush] Flush
    [full-house] Full house, { ranks-high } and { ranks-low }
    [four] Four { ranks-high }
    [straight-flush] Straight flush
   *[high-card] High card
}
rank-high = { $high ->
    [two] two
    [three] three
    [four] four
    [five] five
    [six] six
    [seven] seven
    [eight] eight
    [nine] nine
    [ten] ten
    [jack] jack
    [queen] queen
    [king] king
   *[ace] ace
}
ranks-high = { $high ->
    [two] twos
    [three] threes
    [four] fours
    [five] fives
    [six] sixes
    [seven] sevens
    [eight] eights
    [nine] nines
    [ten] tens
    [jack] jacks
    [queen] queens
    [king] kings
   *[ace] aces
}
ranks-low = { $low ->
    [two] twos
    [three] threes
    [four] fours
    [five] fives
    [six] sixes
    [seven] sevens
    [eight] eights
    [nine] nines
    [ten] tens
    [jack] jacks
    [queen] queens
    [king] kings
   *[ace] aces
}

# The cards.
card-2c = Two of clubs
card-2d = Two of diamonds
card-2h = Two of hearts
card-2s = Two of spades
card-3c = Three of clubs
card-3d = Three of diamonds
card-3h = Three of hearts
card-3s = Three of spades
card-4c = Four of clubs
card-4d = Four of diamonds
card-4h = Four of hearts
card-4s = Four of spades
card-5c = Five of clubs
card-5d = Five of diamonds
card-5h = Five of hearts
card-5s = Five of spades
card-6c = Six of clubs
card-6d = Six of diamonds
card-6h = Six of hearts
card-6s = Six of spades
card-7c = Seven of clubs
card-7d = Seven of diamonds
card-7h = Seven of hearts
card-7s = Seven of spades
card-8c = Eight of clubs
card-8d = Eight of diamonds
card-8h = Eight of hearts
card-8s = Eight of spades
card-9c = Nine of clubs
card-9d = Nine of diamonds
card-9h = Nine of hearts
card-9s = Nine of spades
card-tc = Ten of clubs
card-td = Ten of diamonds
card-th = Ten of hearts
card-ts = Ten of spades
card-jc = Jack of clubs
card-jd = Jack of diamonds
card-jh = Jack of hearts
card-js = Jack of spades
card-qc = Queen of clubs
card-qd = Queen of diamonds
card-qh = Queen of hearts
card-qs = Queen of spades
card-kc = King of clubs
card-kd = King of diamonds
card-kh = King of hearts
card-ks = King of spades
card-ac = Ace of clubs
card-ad = Ace of diamonds
card-ah = Ace of hearts
card-as = Ace of spades
