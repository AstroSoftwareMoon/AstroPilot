# The Windows twin of form.py: a small real window to act on.
param([string]$Out)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$state = @{ query = ''; searched = $null; sent = $false; clicks = 0 }
function Save { [IO.File]::WriteAllText($Out, ($state | ConvertTo-Json -Compress)) }
$form = New-Object Windows.Forms.Form -Property @{ Text = 'Directory'; Width = 560; Height = 260; TopMost = $true; StartPosition = 'CenterScreen' }
$name = New-Object Windows.Forms.TextBox -Property @{ Left = 20; Top = 20; Width = 380; AccessibleName = 'Name' }
$search = New-Object Windows.Forms.Button -Property @{ Left = 420; Top = 18; Width = 100; Text = 'Search' }
$secret = New-Object Windows.Forms.TextBox -Property @{ Left = 20; Top = 60; Width = 500; AccessibleName = 'Password'; UseSystemPasswordChar = $true; Text = 'hunter2' }
$send = New-Object Windows.Forms.Button -Property @{ Left = 20; Top = 130; Width = 500; Text = 'Send' }
$form.Controls.AddRange(@($name, $search, $secret, $send))
$name.Add_TextChanged({ $state.query = $name.Text; Save })
$search.Add_Click({ $state.clicks++; $state.searched = $name.Text; Save })
$send.Add_Click({ $state.sent = $true; Save })
$form.Add_Shown({ $form.Activate(); Save })
[Windows.Forms.Application]::Run($form)
