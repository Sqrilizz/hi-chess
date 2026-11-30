# HI school test

## Goal

Five testers each play one game against HI at every level. This gives 25 local games with the same model and a simple result to compare.

## Before testing

1. Use CachyOS x86_64 with working Vulkan/Mesa drivers.
2. Charge the laptop and keep its power supply connected.
3. Unpack the complete `hi-school` folder.
4. Start `./start-hi.sh` and wait for the board to load.
5. Keep `HI v3 Mixed` selected for every game.
6. Use the same time control for everyone, preferably `5 + 3`.

No accounts, internet access or cloud services are required.

## Tester worksheet

Replace the labels with first names or initials. Mark a box only after the game has a result and its review has opened.

| Tester | Level 1 Beginner | Level 2 Learner | Level 3 Club | Level 4 Strong | Level 5 HI |
|---|---|---|---|---|---|
| Tester 1 | [ ] | [ ] | [ ] | [ ] | [ ] |
| Tester 2 | [ ] | [ ] | [ ] | [ ] | [ ] |
| Tester 3 | [ ] | [ ] | [ ] | [ ] | [ ] |
| Tester 4 | [ ] | [ ] | [ ] | [ ] | [ ] |
| Tester 5 | [ ] | [ ] | [ ] | [ ] | [ ] |

Optional notes:

| Tester | Level | Beat HI? | Main difficulty or bug |
|---|---:|---|---|
|  |  |  |  |
|  |  |  |  |
|  |  |  |  |
|  |  |  |  |
|  |  |  |  |

## Repeat for every game

1. Press **Play** in the top navigation.
2. Enter the tester's name.
3. Select the next level from that tester's row.
4. Keep the model at **HI v3 Mixed**.
5. Choose a color and press **Play**.
6. Play until checkmate, timeout, draw or resignation. If the tester is clearly losing and wants to stop, use **Resign**.
7. Wait for the automatic **Game review**. Record the result, accuracy and any obvious bug.
8. Close the review and start the next game.

The player name, level, model, moves, result and review are saved automatically. A game also appears in **History** while it is still in progress.

## After testing

1. Open **History** and confirm that all 25 games are listed.
2. Check that each game has the expected player name and level.
3. Check that finished games with moves show **Done** in the Review column.
4. Copy the `logs/` folder to a USB drive. Each `.json` file is one complete game.
5. Stop the server with Ctrl+C.

If a browser or engine error appears, write down the exact message, player name, level and approximate time. Do not change engine settings during the test.
