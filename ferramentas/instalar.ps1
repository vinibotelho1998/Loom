# Instala o @NOME@ só para o usuário atual. Abra o Instalar.cmd com dois cliques.
# Com -Tirar, remove o programa e os atalhos, e deixa os ajustes.
param([switch]$Tirar)
$ErrorActionPreference = 'Stop'
$aqui = Split-Path -Parent $MyInvocation.MyCommand.Path
$destino = Join-Path $env:LOCALAPPDATA 'Programs\@NOME@'
$pastas = [Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop')
# Os tipos de arquivo que ele abre, para aparecer no Abrir com e nos aplicativos padrão.
$tipos = '@EXTENSOES@'.Split(' ', [StringSplitOptions]::RemoveEmptyEntries)
$classes = 'HKCU:\Software\Classes'
$arquivo = '@NOME@.Arquivo'
$registro = 'HKCU:\Software\@NOME@\Capabilities'
# Cria a chave só quando ela falta: criar de novo por cima apagaria o que outros programas guardam nela.
function Chave($c) { if (-not (Test-Path $c)) { New-Item $c -Force | Out-Null }; return $c }

# O que o programa pôs no Windows, só ele sabe tirar. Vem antes, porque pode ser ele mesmo sair.
if ($Tirar -and '@AO_TIRAR@' -and (Test-Path "$destino\@EXE@.exe")) { Start-Process "$destino\@EXE@.exe" '@AO_TIRAR@' -Wait }
if (Get-Process '@EXE@' -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$destino*" }) {
    Write-Host 'O @NOME@ está aberto, na janela ou perto do relógio. Feche e rode de novo.'
    exit 1
}
if ($Tirar) {
    foreach ($p in $pastas) { Remove-Item (Join-Path $p '@NOME@.lnk') -ErrorAction SilentlyContinue }
    Remove-Item $destino -Recurse -ErrorAction SilentlyContinue
    # A abertura junto com o Windows, para quem ligou nos ajustes.
    Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' '@NOME@' -ErrorAction SilentlyContinue
    if ($tipos) {
        Remove-Item "$classes\$arquivo", $registro -Recurse -ErrorAction SilentlyContinue
        Remove-ItemProperty 'HKCU:\Software\RegisteredApplications' '@NOME@' -ErrorAction SilentlyContinue
        foreach ($t in $tipos) { Remove-ItemProperty "$classes\.$t\OpenWithProgids" $arquivo -ErrorAction SilentlyContinue }
    }
    Write-Host 'O @NOME@ saiu deste computador. Os ajustes ficaram.'
    exit 0
}
New-Item -ItemType Directory -Force $destino | Out-Null
Get-ChildItem $aqui | Where-Object { $_.Name -notin 'instalar.ps1', 'Instalar.cmd' } | Copy-Item -Destination $destino -Recurse -Force
# Sem isto o Windows pergunta se confia no arquivo toda vez que ele abre.
Get-ChildItem $destino -Recurse -File | Unblock-File

$casca = New-Object -ComObject WScript.Shell
foreach ($p in $pastas) {
    $atalho = $casca.CreateShortcut((Join-Path $p '@NOME@.lnk'))
    $atalho.TargetPath = Join-Path $destino '@EXE@.exe'
    $atalho.WorkingDirectory = [Environment]::GetFolderPath('UserProfile')
    $atalho.Description = '@RESUMO@'
    $atalho.Save()
}
Write-Host "@NOME@ instalado em $destino, com atalho no menu Iniciar e na área de trabalho."

if ($tipos) {
    $exe = Join-Path $destino '@EXE@.exe'
    Set-ItemProperty (Chave "$classes\$arquivo") '(default)' 'Arquivo do @NOME@'
    Set-ItemProperty (Chave "$classes\$arquivo\DefaultIcon") '(default)' "$exe,0"
    Set-ItemProperty (Chave "$classes\$arquivo\shell\open\command") '(default)' "`"$exe`" `"%1`""
    Set-ItemProperty (Chave $registro) 'ApplicationName' '@NOME@'
    Set-ItemProperty $registro 'ApplicationDescription' '@RESUMO@'
    foreach ($t in $tipos) {
        Set-ItemProperty (Chave "$registro\FileAssociations") ".$t" $arquivo
        Set-ItemProperty (Chave "$classes\.$t\OpenWithProgids") $arquivo ''
    }
    Set-ItemProperty (Chave 'HKCU:\Software\RegisteredApplications') '@NOME@' 'Software\@NOME@\Capabilities'
    # O Windows só deixa a própria pessoa escolher o programa padrão, na tela dele.
    if ((Read-Host 'Escolher o @NOME@ como programa padrão agora? Digite s para sim') -match '^\s*s') {
        Start-Process 'ms-settings:defaultapps?registeredAppUser=@NOME@'
    }
}

foreach ($par in '@SUGERE@'.Split(' ', [StringSplitOptions]::RemoveEmptyEntries)) {
    $id, $nome = $par.Split(':')
    if (Get-Command $nome -ErrorAction SilentlyContinue) { continue }
    if ((Read-Host "Falta o programa $nome, que o @NOME@ usa. Instalar agora pelo winget? Digite s para sim") -match '^\s*s') {
        winget install --id $id -e
    }
}
