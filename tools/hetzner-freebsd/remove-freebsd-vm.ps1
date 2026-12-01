<#
Deletes a server made by new-freebsd-vm.ps1 and the run's SSH key if it is still in the account
(same name, same purpose label; the launcher normally deletes it once the image is written), then
lists what is left with the label.

    .\remove-freebsd-vm.ps1 -TokenFile C:\dev\Hetzner_API_Key.md -Id <server id>
#>
param(
    [Parameter(Mandatory)][string]$TokenFile,
    [Parameter(Mandatory)][long]$Id,
    [string]$Purpose = 'rookparcel-freebsd'
)
$ErrorActionPreference = 'Stop'
$main = [regex]::Match((Get-Content -Raw $TokenFile), '(?m)^MAIN TOKEN:\s*([A-Za-z0-9]{64})').Groups[1].Value
if (-not $main) { throw "no MAIN TOKEN in $TokenFile" }
$h = @{ Authorization = "Bearer $main" }
$api = 'https://api.hetzner.cloud/v1'
$sel = [uri]::EscapeDataString("purpose=$Purpose")
$s = (Invoke-RestMethod -Uri "$api/servers/$Id" -Headers $h).server
if ($s.labels.purpose -ne $Purpose) { throw "server $Id ($($s.name)) is not labelled purpose=$Purpose" }
Invoke-RestMethod -Method Delete -Uri "$api/servers/$Id" -Headers $h | Out-Null
"deleted server $Id ($($s.name))"
foreach ($k in (Invoke-RestMethod -Uri "$api/ssh_keys?label_selector=$sel" -Headers $h).ssh_keys) {
    if ($k.name -eq $s.name) {
        try { Invoke-RestMethod -Method Delete -Uri "$api/ssh_keys/$($k.id)" -Headers $h | Out-Null; "deleted key $($k.id) ($($k.name))" } catch { "key $($k.id): $_" }
    }
}
Start-Sleep 3
$left = @((Invoke-RestMethod -Uri "$api/servers?label_selector=$sel" -Headers $h).servers | Where-Object { $_.status -ne 'deleting' })
$keys = @((Invoke-RestMethod -Uri "$api/ssh_keys?label_selector=$sel" -Headers $h).ssh_keys)
"$Purpose servers left: $($left.Count) $(($left | ForEach-Object { "$($_.id) $($_.name)" }) -join ', '); keys left: $($keys.Count)"
