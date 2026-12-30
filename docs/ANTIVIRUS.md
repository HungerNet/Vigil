# Antivirus and download warnings

Your browser, Windows, or your antivirus may warn you about Vigil, or stop it. This guide says why, how to make sure that you have the real Vigil, and what to click on
each screen.

**The short version**

1. Download Vigil only from [github.com/HungerNet/Vigil/releases](https://github.com/HungerNet/Vigil/releases).
2. If the browser holds the file back, [keep it](#step-1-the-download).
3. [Check that it is the real file](#step-2-check-the-file). It takes a minute.
4. Start it. If Windows shows a blue window, click **More info** and then **Run anyway**.
5. If an antivirus removes it, [allow this one file](#step-4-the-antivirus), and leave the antivirus on.

**Never turn your antivirus off for Vigil.** You don't need to, and we will never ask you to.

## Which screen do you see?

| What it says | What it means | Go to |
|---|---|---|
| "… isn't commonly downloaded", "Suspicious download", "Unverified download" | Few people have downloaded this version yet | [Step 1](#step-1-the-download) |
| "Windows protected your PC" | Windows doesn't know this version yet | [Step 3](#step-3-the-first-start) |
| "The publisher could not be verified" | Vigil has no Windows signature yet | [Step 3](#step-3-the-first-start) |
| "Threats found", "Threat blocked", or the file is suddenly gone | An antivirus took it for something bad | [Step 4](#step-4-the-antivirus) |
| "Smart App Control blocked an app" | Windows allows only programs that it knows or that are signed | [Smart App Control](#smart-app-control) |
| Vigil starts, but says that a file is missing or that it could not connect to the game | An antivirus may have removed a part of it | [Vigil's files](#vigils-files) |
| "Do you want to allow this app to make changes to your device?" | **Stop. This is not Vigil.** Vigil never asks for administrator rights | [When to stop](#when-to-stop) |

The words differ a little between versions of Windows and browsers.

## Why does this happen?

There are two different reasons.

**Windows and the browser don't know the file yet.** They trust a program once many people have downloaded it, or once its maker has paid for a signature and built up a good
name. Vigil has no such signature yet, so
[every new version starts from zero](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation). Such a warning says "we don't know this", not
"this is a virus".

**Vigil does something that some malware does, too.** To show its menu inside Minecraft, Vigil Inject has to load itself into the running game. Cheats and some viruses use the
same technique, so an antivirus may guess that Vigil is one of them. Names with `Generic`, `Heur`, `Suspicious`, `Injector`, or `!ml` at the end are usually such guesses.

Vigil does not hide from antivirus programs. Its [source code](https://github.com/HungerNet/Vigil) is public, GitHub's computers build every release from it, and the
[trust audit](TRUST_AUDIT.md) lists everything in it that security programs look at.

Still, a warning is there for a reason, and you decide. If you aren't sure, don't start the file, and [ask us](#it-still-does-not-work) first.

## Would Vigil Mod be easier?

Often, yes. If you play with Fabric, Forge, or NeoForge, take **`Vigil-Mod-<version>.jar`** instead and put it into your `mods` folder. The game loads it like any other mod, so
"Windows protected your PC" doesn't appear. It does the same as Vigil Inject in the game.

Your browser may still ask about the download, and an antivirus can still react to the mod's library ([Vigil's files](#vigils-files)).

For Lunar Client and for the game without a mod loader you need Vigil Inject.

## Step 1: the download

Download **`Vigil-Inject-<version>-windows.exe`** from the [latest release](https://github.com/HungerNet/Vigil/releases). Download **`SHA256SUMS`** from the same page as well: you need it in step 2.

### Microsoft Edge

1. Open the downloads with `Ctrl` + `J`.
2. Point at the Vigil file, and click the **three dots** (…) next to it.
3. Click **Keep**.
4. Click **Show more**, and then **Keep anyway**.

### Google Chrome

1. Open the downloads with `Ctrl` + `J`.
2. Next to the Vigil file, open the warning or the **three dots**.
3. Click **Keep**, or **Download suspicious file**. The words depend on your version of Chrome.

Does Chrome call it **dangerous** instead of suspicious? Chrome means that more seriously. Don't keep the file, and [tell us](#it-still-does-not-work).

### Firefox

1. Click the **downloads arrow** at the top right.
2. Click the Vigil file, or the arrow next to it.
3. Click **Allow download**.

### Opera, Brave, Vivaldi, and others

They are built on the same base as Chrome and work much like it: open the downloads with `Ctrl` + `J`, and choose **Keep** next to the file.

If there is no way to keep the file, the computer probably belongs to a school or a company that doesn't allow it. Ask the person who looks after it.

## Step 2: check the file

This shows whether your file is exactly the one from our release page, and not damaged or swapped on the way. Do it **before** you start or allow anything.

1. Make sure that the Vigil file and `SHA256SUMS` are both in your **Downloads** folder.
2. Open the Start menu, type `powershell`, and open **Windows PowerShell**. You don't need "Run as administrator".
3. Copy these lines, paste them with a right click, and press `Enter`:

```powershell
cd "$HOME\Downloads"
$file = Get-ChildItem Vigil-Inject-*windows*.exe | Sort-Object LastWriteTime | Select-Object -Last 1
$hash = (Get-FileHash $file).Hash
if (Select-String -Path SHA256SUMS* -SimpleMatch $hash -Quiet) { "OK: $($file.Name) is the real file" } else { "STOP: this is not the file from the release" }
```

* **"OK: …"**: go on with step 3.
* **"STOP: …"**: don't start the file. Perhaps `SHA256SUMS` is from another version, or the download was cut off. Delete both, download both again from the same release,
  and check once more. If it still says STOP, [tell us](#it-still-does-not-work).
* **Red text**: one of the two files isn't in your Downloads folder. Move it there and try again.

For Vigil Mod, write `Vigil-Mod-*.jar` in the second line instead of `Vigil-Inject-*windows*.exe`.

To check it with your own eyes, run `Get-FileHash` with the name of the file, and compare the long number with the one in `SHA256SUMS`, which opens in Notepad. Capital and small letters
make no difference.

The check doesn't prove that a program is harmless. It proves that you have the same file as everybody else who got it from our page.

## Step 3: the first start

**"Windows protected your PC"** (a blue window)

1. Click **More info**.
2. It says "Unknown publisher". That is right for Vigil at the moment.
3. Click **Run anyway**.

**"The publisher could not be verified. Are you sure you want to run this software?"**

Click **Run**.

Windows asks once for each file that you download. If you install Vigil, its updates come without your browser, so these screens normally don't come back.

### Smart App Control

Some computers with Windows 11 have Smart App Control. It blocks programs that Windows doesn't know, and
[it can't make an exception for a single one](https://support.microsoft.com/en-us/topic/what-is-smart-app-control-285ea03d-fa88-4d56-882e-6698afdb7003). Vigil Mod probably doesn't help either, because its library has no
signature yet.

So Vigil can't run while Smart App Control is on. You could switch it off for the whole computer (Windows Security → App & browser control → Smart App Control settings), but then it
protects you from nothing else either, and on some versions of Windows it is hard to get back. **We don't recommend that just for Vigil.**

## Step 4: the antivirus

Check the file first ([step 2](#step-2-check-the-file)). If the antivirus has already taken it away, download it again, and check it before you allow it.

Allow **only the Vigil file or this one detection**, not your whole Downloads folder and never all of drive C.

### Windows Security (Windows Defender)

1. Open the Start menu, type `Windows Security`, and open it.
2. Click **Virus & threat protection**, and then **Protection history**.
3. Click the entry about Vigil. Look at **Affected items**: it has to be the Vigil file, or a file from [the list below](#vigils-files).
4. Click **Actions**, and then what is there:
   * **Allow on device** or **Allow**, if it was found or blocked. "Allow" counts from the next time on, so download the file again.
   * **Restore**, if it is in quarantine.
5. If the file is gone, download it again.

Windows may ask for an administrator here. That question comes from Windows Security, not from Vigil.

**It comes back every time?** Then make an exception for the one file:

1. In **Virus & threat protection**, click **Manage settings** (under "Virus & threat protection settings").
2. Scroll down to **Exclusions**, and click **Add or remove exclusions**.
3. Click **Add an exclusion** → **File**, and choose the Vigil file.

**Where did I allow it?** Protection history shows only the last two weeks. What you allowed before is in **Virus & threat protection → Allowed threats**, and exceptions are in
**Exclusions**.

### Malwarebytes

1. Open Malwarebytes, and click **Detection History**.
2. In **Quarantined items**, tick the Vigil file, tick **Exclude this from future detections**, and click **Restore**.

To allow it before it is taken away: **Detection History** → **Allow List** → **Add** → **Allow a file or folder**, and choose the Vigil file.
([Malwarebytes' help](https://help.malwarebytes.com/hc/en-us/articles/31589453538075-Allow-or-block-items-using-Malwarebytes-Allow-list))

### Avast and AVG

Open **Protection** → **Quarantine**, click the three dots next to the Vigil file, and choose **Restore and add exception**.
([Avast's help](https://support.avast.com/en-us/article/21))

### ESET

Open **Tools** → **Quarantine**, right click the Vigil file, and choose **Restore and exclude from scanning**.
([ESET's help](https://support.eset.com/en/kb3195-restore-a-quarantined-file-in-eset-windows-home-products))

### Bitdefender

Add the Vigil file to the exceptions of the antivirus first, and then restore it from the quarantine.
([Bitdefender's help](https://www.bitdefender.com/consumer/support/answer/125476/))

### Norton, McAfee, Kaspersky, and others

The names differ, but there are always two places:

1. **Quarantine**, "Security history" or "Reports": here you restore the file.
2. **Exceptions**, "Exclusions", "Allowed" or "Trusted applications": here you allow it, so that it stays.

Search the web for the name of your antivirus and "add exception", and take the page of its maker.

**Two antivirus programs?** Many people have Windows Defender and another one. If allowing Vigil in one doesn't help, look in the other.

## Vigil's files

Before you allow something, compare it with this list. To open such a folder, paste its address into the address bar of the Explorer.

| File | What it is |
|---|---|
| `Vigil-Inject-<version>-windows.exe`, in your Downloads | What you downloaded |
| `%LOCALAPPDATA%\Programs\Vigil\Vigil.exe` | The same program, if you installed it |
| `%LOCALAPPDATA%\Vigil\runtime\Vigil-<version>.dll` | The part that runs inside the game |
| `Vigil-Mod-<version>.jar`, in your `mods` folder | Vigil Mod |
| `%LOCALAPPDATA%\Vigil\mod\<letters and numbers>\Vigil-mod.dll` | The part of Vigil Mod that runs inside the game |

If your antivirus removed the `.dll`, allow it like the program, and start Vigil again: it puts the file back by itself. For Vigil Mod, start the game again.

A new version is a new file, so an antivirus may ask again after an update. If it does so each time, you can make an exception for the folder `%LOCALAPPDATA%\Vigil\runtime`. Do
this only if nothing else helps: the antivirus then no longer looks at anything in that folder.

## When to stop

Close the window, delete the file, and don't allow it if one of these is true:

* It didn't come from [github.com/HungerNet/Vigil/releases](https://github.com/HungerNet/Vigil/releases). Don't take Vigil from YouTube descriptions, file hosts, or files that somebody sends
  you on Discord, not even "a version without the virus warning".
* The check in step 2 says **STOP**.
* "Vigil" asks for administrator rights, your Minecraft password, or a code from your e-mail. The real one never does.
* Somebody tells you to turn your antivirus off.
* The warning is about a file that isn't in [the list above](#vigils-files).

Did you already start such a file? Run a full scan with your antivirus, and change your Microsoft and Discord passwords from another device.

## macOS and Linux

**macOS** refuses the first time, because Vigil isn't registered with Apple. Open **System Settings → Privacy & Security**, scroll down, click **Open Anyway**, and open Vigil again.

**Linux** has no such window. You only allow the file to run: right click → Properties → Executable, or `chmod +x Vigil-Inject-*-linux` in a terminal.

You can check the file on both in a terminal, in the folder with the download and `SHA256SUMS`:

```sh
shasum -a 256 --ignore-missing -c SHA256SUMS
```

(If Linux doesn't know `shasum`: `sha256sum --ignore-missing -c SHA256SUMS`.) It has to say `OK` behind the name of your file.

## Taking it back

Once you no longer use Vigil, remove what you allowed:

* **Windows Security**: Virus & threat protection → **Allowed threats** → choose the entry → **Don't allow**. For exceptions: **Add or remove exclusions** → choose it → **Remove**.
* **Another antivirus**: the same list in which you added it.
* **Vigil itself**: the menu of its icon, or Windows' list of apps. Vigil Mod: delete its file from `mods`.

## It still does not work

[Open an issue](https://github.com/HungerNet/Vigil/issues), and tell us:

* the version of Vigil, and whether it is Inject or Mod
* the name of your antivirus
* **the exact name of the detection**, for example `Trojan:Win32/…!ml`. A picture of the message is best. Cover your user name, because issues are public
* what the check in step 2 said

You can also help everybody by reporting the false alarm to the maker of your antivirus, for Windows Defender [here](https://www.microsoft.com/wdsi/filesubmission). The fewer warnings there are, the
less anybody needs this page.
