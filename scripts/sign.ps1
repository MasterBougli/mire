<#
.SYNOPSIS
    Signe mire.exe (Authenticode, SHA-256, avec horodatage).

.DESCRIPTION
    Une signature de code identifie l'éditeur de l'exécutable. C'est le moyen le plus
    efficace de limiter les faux positifs des antivirus et l'avertissement SmartScreen.
    Il faut un certificat de signature de code délivré par une autorité reconnue : un
    certificat auto-signé ne sert qu'aux essais sur ta propre machine.

    L'horodatage garde la signature valable après l'expiration du certificat.

.EXAMPLE
    .\scripts\sign.ps1 -Thumbprint 0123456789ABCDEF0123456789ABCDEF01234567
    Certificat installé dans le magasin « Personnel » de Windows.

.EXAMPLE
    .\scripts\sign.ps1 -PfxPath C:\certs\mire.pfx
    Certificat dans un fichier .pfx (le mot de passe est demandé, jamais passé en clair).
#>
[CmdletBinding(DefaultParameterSetName = 'Store')]
param(
    [Parameter(ParameterSetName = 'Store', Mandatory)]
    [string] $Thumbprint,

    [Parameter(ParameterSetName = 'Pfx', Mandatory)]
    [string] $PfxPath,

    [string] $Exe,

    [string] $TimestampServer = 'http://timestamp.digicert.com'
)

$ErrorActionPreference = 'Stop'

if (-not $Exe) {
    $Exe = Join-Path $PSScriptRoot '..\target\release\mire.exe'
}
if (-not (Test-Path -LiteralPath $Exe)) {
    throw "Exécutable introuvable : $Exe. Compile d'abord avec « cargo build --release »."
}
$Exe = (Resolve-Path -LiteralPath $Exe).Path

if ($PSCmdlet.ParameterSetName -eq 'Store') {
    $wanted = ($Thumbprint -replace '\s', '').ToUpperInvariant()
    $cert = Get-ChildItem Cert:\CurrentUser\My, Cert:\LocalMachine\My |
        Where-Object { $_.Thumbprint -eq $wanted } |
        Select-Object -First 1
    if (-not $cert) {
        throw "Certificat $wanted introuvable dans les magasins « Personnel » (utilisateur et ordinateur)."
    }
}
else {
    $cert = Get-PfxCertificate -FilePath $PfxPath
}

if (-not $cert.HasPrivateKey) {
    throw "Ce certificat n'a pas de clé privée accessible : impossible de signer avec."
}
$codeSigning = '1.3.6.1.5.5.7.3.3'
if ($cert.EnhancedKeyUsageList -and ($cert.EnhancedKeyUsageList.ObjectId -notcontains $codeSigning)) {
    Write-Warning "Ce certificat n'est pas prévu pour la signature de code : Windows risque de refuser la signature."
}

$result = Set-AuthenticodeSignature -FilePath $Exe -Certificate $cert `
    -HashAlgorithm SHA256 -TimestampServer $TimestampServer
if ($result.Status -ne 'Valid') {
    throw "Signature refusée : $($result.Status). $($result.StatusMessage)"
}

Write-Host "Signé : $Exe"
Get-AuthenticodeSignature -FilePath $Exe |
    Format-List Status, StatusMessage, SignerCertificate, TimeStamperCertificate
