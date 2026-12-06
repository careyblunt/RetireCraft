---
issue: 409
title: The window does not say when the data folder is in a synced folder
headless: no. The command-line tool does not warn either.
---

docs/07 §8.1 and §15.4 ask the app to notice a data folder inside OneDrive, iCloud Drive or Dropbox and say so, offering a local folder. Start (#389) now lists the data folder's households but gives no such notice: no operation reports the data root or its sync service, so it needs a contract change, which #409 tracks. Start also reads every household file again on the window's thread each time it is shown, which a slow or synced folder may stall.
