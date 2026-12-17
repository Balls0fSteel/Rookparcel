# Transfer cap

This page covers Rookparcel's Transfer Cap: a limit on how much data Rookparcel may send and receive over a period, after which it stops every transfer. It is meant for mobile data plans and other connections that bill or throttle by the byte. It works like the Transfer Cap of µTorrent 2.2.1.

*New in 1.3.47 (the page and the cap), 1.3.48 (metered-connection detection on Windows, GTK and `rookparcel-nox`) and 1.3.49 (the Speed tab's graphs). Not in a published release yet.*

## What it does

You choose an amount, for example 30 GB, and a period: either the last few days, or each month from a day you pick (your plan's billing day). Rookparcel counts the traffic of that period. At 90 % of the cap it can warn you. When the cap is reached it stops every transfer: torrents halt, the DHT stops and incoming connections are refused. Transfers start again by themselves when the period falls below the cap (for example when the oldest day drops out, or the new month begins), when you raise the cap or turn it off, or when you choose **Resume Anyway**.

The cap is off until you turn it on.

## Setting it up

1. Open **Options > Preferences > Transfer Cap**.
2. Tick **Enable Transfer Cap**.
3. Under **Limit type:** choose which traffic counts: **Uploads**, **Downloads** or **Uploads + Downloads**.
4. Type the amount in **Bandwidth cap:** and choose **MB** or **GB** beside it. The default amount is 30 GB.
5. Under **Time period:** choose **The last days** (and set **Days:**) or **Each month** (and set **Starts on day:**).
6. Under **Count traffic:** choose when the traffic counts. Leave **Always** unless you want the cap only on a metered connection ([see below](#on-metered-connections)).
7. Leave **Warn me at 90 % of the cap** ticked if you want a notice before the cap is reached.
8. Click **OK**.

If the amount is zero, **OK** is refused with "The transfer cap must be greater than zero." If you chose an adapter under **Count traffic:** that is no longer in the list, it asks you to "Choose the network adapter whose traffic counts toward the cap."

## The settings

| Setting | What it does |
|---|---|
| **Enable Transfer Cap** | Stops every transfer once the traffic in the period reaches the cap, until the period drops below it, the cap is raised or **Resume Anyway** is chosen. The DHT stops too. |
| **Limit type:** | Which traffic counts toward the cap: **Uploads** (what Rookparcel sends), **Downloads** (what it receives) or **Uploads + Downloads**. |
| **Bandwidth cap:** | The cap, with **MB** or **GB** beside it. These are binary units, as everywhere in Rookparcel: 1 GB is 1024 MB. |
| **Time period:** | **The last days**: today and the days before it, so each day the oldest day leaves. **Each month**: from midnight on the day below, as a phone plan's bill. |
| **Days:** | For **The last days**: how many days, today included, the cap covers (1 to 31). |
| **Starts on day:** | For **Each month**: the day of the month the period starts again at local midnight (1 to 31). Day 29, 30 or 31 means the last day of a shorter month. |
| **Count traffic:** | When traffic counts: **Always**, **On metered connections**, or **While *adapter* is connected**, with one entry for each network adapter. Traffic that does not count is still in the history. |
| **Warn me at 90 % of the cap** | Shows a notice once the period reaches 90 % of the cap; again only after it has fallen below 80 %. |
| **Usage history for selected period** | The traffic counted in the current period and a chart ([see below](#the-usage-history)), with **Reset History** and **Resume Anyway**. |

The page's dates use your computer's local days and time zone.

## What counts

Rookparcel counts all of its traffic on the network, headers included: data to and from peers, the DHT, trackers and web seeds. Your provider's meter may still differ a little. RSS feeds, searches and update checks are not counted.

## The warning and the stop

- **At 90 %**, with **Warn me at 90 % of the cap** on, you get a notice: "Transfer cap: 90.2 % used (…)." with your own numbers. It comes again only after the usage has fallen below 80 %.
- **At the cap**, you get "Transfer cap reached (…): every transfer is stopped." and the status bar shows **Stopped by transfer cap**. Click it to open the Transfer Cap page (its tooltip says "Click to open the transfer cap settings").
- **When transfers run again**, the Logger says "Transfer cap: transfers run again."

The notices appear as a notification of the system (a tray balloon on Windows, see [Tray, notifications and startup](Tray-notifications-and-startup)) when **Show balloon notifications in tray** is on, and every one is also written to the Logger.

**Resume Anyway** (a button on the Transfer Cap page) lets transfers run past the cap until the period drops below it or the cap's settings change. It lasts across a restart. While it is in force the status bar shows **Over the transfer cap**.

**Reset History** forgets every day's traffic, so the period starts again from nothing. It asks "Reset the transfer cap's usage history? This cannot be undone." and it cannot be undone.

## On metered connections

A metered connection is one where you pay by the byte or have a limited allowance, such as a mobile plan or a phone's hotspot. With **Count traffic:** set to **On metered connections**, only the traffic sent while the system says the connection is metered, or cannot tell, counts toward the cap, and the cap stops transfers only then.

How the system tells:

| System | Counts as metered |
|---|---|
| Windows | The network's cost is fixed or variable: **Metered connection** in Windows' network settings, or a cellular link. Rookparcel asks about once a minute. |
| macOS | The connection is *expensive* (a cellular link or a phone's hotspot) or *constrained* (Low Data Mode on the interface). |
| Linux | With the GTK window: the metered setting of NetworkManager, through GIO. With `rookparcel-nox`: NetworkManager's metered setting, read through `busctl` about once a minute, if `busctl` and NetworkManager are there. |
| FreeBSD, containers, anywhere else | Unknown. |

When the system cannot tell, the page says "This system cannot tell whether the connection is metered, so all traffic counts." and the cap applies. When the connection is not metered, it says "The cap does not apply now: traffic does not count toward it."

### Choosing an adapter instead

**While *adapter* is connected** counts traffic only while that network adapter is connected, for example your phone's tethering. It works on every system.

## The usage history

Under **Usage history for selected period** the page shows:

- how much is used, like "1.2 GB of 30.0 GB used (4.0 %)", or "The transfer cap is off.";
- **Uploaded:** and **Downloaded:** for the period, and "Since *date*", and for **Each month** "Starts again on *date*";
- a chart with one bar for each day. Downloads are drawn under uploads in the Speed graph's colours, the days of the current period are shaded, the running total is a line in the accent colour and the cap is a line in the text colour.

If the history file cannot be read, the page says "The usage history could not be read and started again."; if it cannot be written, "The usage history cannot be saved."

## Statistics and the Speed tab

**Help > Statistics** has two groups for the cap:

- **Today**: **Uploaded:** and **Downloaded:** since local midnight.
- **Transfer Cap**: **Used:** (the same line as above, or "The transfer cap is off.") and **Period Since:**.

The **Speed** tab of the details panel has a drop-down for its graph (as in µTorrent 2.2.1):

- **Uploads + Downloads**: the rates of the last ten minutes, as before.
- **Transfer Cap**: the period so far against the cap. While the cap is off the tab says so.
- **Transfer History**: every byte counted, a bar for each day over 60 days, with no cap line, whether or not the traffic counted toward the cap.

The choice lasts until you close Rookparcel. See [Torrent details and files](Torrent-details-and-files#speed).

## Where the history is kept

The history is the file `usage.dat`, in the same folder as the torrent list (the `state` folder on Windows and macOS). It holds the traffic of each day for the last 400 days. See [Where Rookparcel keeps its files](Where-Rookparcel-keeps-its-files).

To start again, use **Reset History**. Moving the folder moves the history with it.

## What differs by platform

- **Windows:** the page, the status bar's click and the tray balloons are as described above.
- **GTK (Linux, BSD):** the same page and status bar; the notices are desktop notifications.
- **macOS:** the same page and status bar; the notices are user notifications. The metered check uses the system's *expensive* and *constrained* flags.
- **Web UI:** the Web UI's Preferences have the Transfer Cap page too, with the chart and the buttons. A notice shows as a banner, which you can close, and the status bar's **Stopped by transfer cap** opens the page. The Web UI of a desktop window or of `rookparcel-nox` shows the cap of the program it runs in.
- **Remote windows:** a window connected to another Rookparcel ([Remote control](Remote-control)) follows its server's cap and history, not those of your own computer.
- **`rookparcel-nox`:** with no window, it prints the warning and the stop in its console. Set the cap in the Web UI's Preferences; see [Running rookparcel-nox](Running-rookparcel-nox).

## Related pages

- [Speed limits and scheduler](Speed-limits-and-scheduler)
- [Queueing and seeding](Queueing-and-seeding)
- [Preferences reference](Preferences-reference#transfer-cap)
- [Web UI](Web-UI)
