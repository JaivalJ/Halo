# Sign Halo for Windows with SignPath Foundation

Halo uses the SignPath Foundation program for free open-source code signing once the project is approved and the repository is configured. Until then, the Windows workflow builds and tests an unsigned release ZIP. [SignPath Foundation terms](https://signpath.org/terms.html)

## Set up signing

1. Apply to the SignPath Foundation open-source program using the [draft application answers](SIGNPATH-APPLICATION.md). [Application form](https://signpath.org/apply)
2. Enable multi-factor authentication on both GitHub and SignPath. JaivalJ is Halo’s committer, reviewer, and release approver.
3. After approval, create the **Halo** project in SignPath. Add **GitHub.com** as a trusted build system, link it to the project, and install the SignPath GitHub App with access to `JaivalJ/Halo`. [SignPath GitHub integration](https://docs.signpath.io/trusted-build-systems/github)
4. Upload [`.signpath/artifact-configuration.xml`](../.signpath/artifact-configuration.xml) as the project’s default artifact configuration. Create a release signing policy that uses the Foundation certificate and requires manual approval by JaivalJ. Give the CI API token submit access for that policy. [SignPath project setup](https://docs.signpath.io/projects)
5. In the repository’s Actions settings, add `SIGNPATH_API_TOKEN` as a secret. Add `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG`, and `SIGNPATH_SIGNING_POLICY_SLUG` as repository variables using the values from SignPath.
6. After SignPath approves Halo, uncomment the attribution in the README’s **Code signing policy** section and remove the `enable once SignPath approves` comment. Link to that section from the signed download or release page. Update the README’s SmartScreen instructions when a signed ZIP is available.

## Build and approve a release

Run **Windows portable build** for the release tag. The workflow builds `Halo.exe` and uploads it inside a GitHub Actions artifact ZIP. SignPath checks the executable’s product name and compares its file and product versions with the Cargo package version supplied by the workflow. Approve each release’s signing request in SignPath within the workflow’s one-hour wait. The workflow packages the returned executable and runs the browser and native-host tests from the extracted release ZIP. [SignPath artifact configuration](https://docs.signpath.io/artifact-configuration/syntax)

If any signing value is missing, the workflow packages the unsigned executable. A configured signing request that fails or times out fails the build. Published signed ZIPs should come from the workflow artifact named `halo-windows-x64`.

## Verify a release

Extract the release ZIP and run these commands from its Halo folder in PowerShell.

```powershell
Get-AuthenticodeSignature .\Halo.exe | Format-List Status, StatusMessage, SignerCertificate
(Get-Item .\Halo.exe).VersionInfo | Format-List ProductName, ProductVersion, FileVersion
```

For a signed release, check for `Valid` and a signer certificate issued to SignPath Foundation. ProductName should be `Halo`. ProductVersion and FileVersion should match the release version. Compare the ZIP’s SHA-256 hash with `SHA256SUMS.txt` from the same workflow artifact.
