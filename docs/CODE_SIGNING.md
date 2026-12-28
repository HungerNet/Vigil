# Code signing policy

**Today, Vigil's releases carry no Windows signature.** Windows therefore says "Unknown publisher" at the first start. Until that changes, compare your download with
the release's `SHA256SUMS`: [the guide](ANTIVIRUS.md) says how, and what to click when something warns you.

This page is what a signature will stand for once there is one.

* **What is signed.** Only `Vigil.exe` and the `Vigil.dll` inside it, built by this repository's
  [release workflow](../.github/workflows/release.yml) from the commit that the release names. Nothing built on someone's own computer, nothing by others.
* **Who decides.** Changes by people without write access are reviewed by someone who has it before they are merged. Every single release is approved by an owner
  of [HungerNet](https://github.com/HungerNet). Everyone with write access signs in with two factors.
* **What Vigil does to your computer** is in the [trust audit](TRUST_AUDIT.md), and how to remove it in the [README](../README.md).
* **Privacy.** See the [privacy policy](PRIVACY.md).

A wrong or misused signature, or a program that calls itself Vigil and is not: please
[open an issue](https://github.com/HungerNet/Vigil/issues).

## Vigil's own update signature

It is something else and has nothing to do with Windows: an installed Vigil takes an update only if it is signed with a key that this project alone holds
([release process](RELEASE_PROCESS.md)).
