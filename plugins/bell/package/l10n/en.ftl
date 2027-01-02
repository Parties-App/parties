plugin-name = Bell
plugin-summary = A bell for the room. Everybody can ring it.

silent = Nobody rang yet
rang = { $count ->
    [1] { $who } rang first
   *[other] { $who } rang last. That makes { $count }
}
ring = Ring
swings = Until it can be rung again
