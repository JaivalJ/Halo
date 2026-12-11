# Sign Halo for Windows

Azure Artifact Signing, formerly Trusted Signing, costs about US$10 per month on the Basic plan and requires identity validation. SignPath Foundation offers free signing for qualifying open-source projects through an application. [Azure pricing and identity validation](https://azure.microsoft.com/en-us/products/artifact-signing/) · [Apply to SignPath Foundation](https://signpath.org/)

## GitHub Actions with Azure

1. Create an Artifact Signing account, complete identity validation, and create a public-trust certificate profile. Give the Entra application the **Artifact Signing Certificate Profile Signer** role on the profile. [Azure setup](https://learn.microsoft.com/en-us/azure/trusted-signing/how-to-signing-integrations)
2. Configure a federated credential for `JaivalJ/Halo` that matches the GitHub ref you will use to sign. Release tags and manual runs from a branch have different OIDC subjects. [Configure Azure OIDC](https://docs.github.com/en/actions/how-tos/secure-your-work/security-harden-deployments/oidc-in-azure)
3. In the repository’s Actions secrets, set `AZURE_CLIENT_ID`, `AZURE_TENANT_ID`, and `AZURE_SUBSCRIPTION_ID`. Set `AZURE_SIGNING_ENDPOINT` to the regional service URL, `AZURE_SIGNING_ACCOUNT` to the signing account name, and `AZURE_SIGNING_PROFILE` to the certificate profile name.
4. Run **Windows portable build** from the trusted ref. The workflow uses `azure/login` and the Azure Artifact Signing action. When the six secrets are present, it signs `halo.exe` before packaging. With any missing secret, it produces an unsigned ZIP. [Azure Artifact Signing action](https://github.com/Azure/artifact-signing-action)

## Local packaging

Run `./tools/package.ps1` for an unsigned build. For Azure signing, install the client tools and make `signtool.exe` available on `PATH`. Authenticate with Azure, then set the signing command and the paths to the Dlib and metadata JSON. [Azure SignTool and metadata setup](https://learn.microsoft.com/en-us/azure/trusted-signing/how-to-signing-integrations)

```powershell
$env:HALO_SIGN_COMMAND = 'azure'
$env:HALO_SIGN_DLIB = 'C:\Signing\Azure.CodeSigning.Dlib.dll'
$env:HALO_SIGN_METADATA = 'C:\Signing\metadata.json'
./tools/package.ps1
```

For another signing service, set `HALO_SIGN_COMMAND` to a trusted PowerShell command template such as `& 'C:\Signing\sign-halo.ps1' {file}`. The script substitutes the quoted path to the staged `Halo.exe`. Leave `{file}` unquoted in the template. The signing command must throw or return a nonzero exit code on failure.

Extract the resulting ZIP and verify that the status is `Valid` and that the certificate shows the expected publisher.

```powershell
Get-AuthenticodeSignature -LiteralPath '.\Halo-0.8.0-windows-x64\Halo.exe' |
    Format-List Status, StatusMessage, SignerCertificate, TimeStamperCertificate
```
