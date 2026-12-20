# Instala o MSI, abre o programa como administrador e como usuário comum, e desinstala.
# Uso: experimentar.ps1 <msi> [-De <msi da 1.4>], que instala a 1.4 antes, usa e atualiza por cima.
param([Parameter(Mandatory)] [string] $Msi, [string] $De)
$ErrorActionPreference = 'Stop'
$Msi = (Resolve-Path $Msi).Path
$pasta = "$env:ProgramFiles\Validador eSocial"
$exe = "$pasta\validador-esocial.exe"

function Abrir($porta, $extra) {
  $p = Start-Process $exe "-sem-navegador -porta $porta" -PassThru -WorkingDirectory $pasta @extra
  $r = $null
  foreach ($i in 1..60) {
    try { $r = Invoke-WebRequest "http://localhost:$porta/login" -TimeoutSec 5; break } catch { if ($p.HasExited) { break }; Start-Sleep -Milliseconds 500 }
  }
  if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force; Wait-Process -Id $p.Id -ErrorAction SilentlyContinue }
  return [bool]($r -and $r.Content -match 'csrf_token')
}

if ($De) {
  # O MSI da 1.4 é de 32 bits e gravava os dados na pasta do programa.
  $novo = $pasta, $exe
  $pasta = "${env:ProgramFiles(x86)}\Validador eSocial"; $exe = "$pasta\validador-esocial.exe"
  Start-Process msiexec "/i `"$((Resolve-Path $De).Path)`" /qn" -Wait
  if (-not (Abrir 8765 @{})) { throw 'a versão 1.4 não abriu' }
  $senhaAntiga = (Get-FileHash "$pasta\dados\auth.json").Hash
  $pasta, $exe = $novo
}

$p = Start-Process msiexec "/i `"$Msi`" /qn /l*v msi.log" -Wait -PassThru
if ($p.ExitCode) { Get-Content msi.log -Tail 60; throw "msiexec saiu com $($p.ExitCode)" }
if (-not (Test-Path $exe)) { throw 'o MSI não instalou em Arquivos de Programas' }

# Conta sem privilégio, como a de quem só usa o computador. Primeiro ela: o administrador criaria a pasta.
$senha = ConvertTo-SecureString ("Aa1!" + [guid]::NewGuid().ToString('N').Substring(0, 12)) -AsPlainText -Force
New-LocalUser 'usuariocomum' -Password $senha | Out-Null
Add-LocalGroupMember -SID 'S-1-5-32-545' -Member 'usuariocomum' -ErrorAction SilentlyContinue
$cred = [pscredential]::new("$env:COMPUTERNAME\usuariocomum", $senha)
$comum = Abrir 8767 @{ Credential = $cred; LoadUserProfile = $true; UseNewEnvironment = $true }
$dados = Get-ChildItem "$env:SystemDrive\Users\usuariocomum*\AppData\Local\validador-esocial\esocial.db" -ErrorAction SilentlyContinue
$adm = Abrir 8766 @{}
$naPasta = Test-Path "$pasta\dados"
"instalou em: $pasta`nabre para usuário comum: $comum`nabre para administrador: $adm`ngravou na pasta do programa: $naPasta" | Tee-Object msi-resultado.txt

$p = Start-Process msiexec "/x `"$Msi`" /qn" -Wait -PassThru
if ($p.ExitCode -or (Test-Path $exe)) { throw 'a desinstalação falhou' }
if (-not $adm) { throw 'a tela de entrada não abriu para o administrador' }
if (-not $comum -or -not $dados) { throw 'não abriu para o usuário comum, ou o banco não foi para a pasta dele' }
if (-not (Test-Path "$env:LOCALAPPDATA\validador-esocial\esocial.db")) { throw 'o banco não foi para a pasta do usuário' }
if ($De) {
  if (Test-Path "${env:ProgramFiles(x86)}\Validador eSocial\validador-esocial.exe") { throw 'a versão 1.4 continuou instalada' }
  foreach ($d in "$env:LOCALAPPDATA\validador-esocial", $dados.DirectoryName) {
    if ((Get-FileHash "$d\auth.json").Hash -ne $senhaAntiga) { throw "os dados da 1.4 não vieram para $d" }
  }
  'atualização da 1.4: dados vieram'
}
if ($naPasta) { throw 'gravou na pasta do programa' }
