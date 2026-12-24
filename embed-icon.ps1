# SPDX-License-Identifier: GPL-3.0-only
# Copyright (c) 2026 L7Tray contributors

$ErrorActionPreference="Stop"
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class L7Resources {
[DllImport("kernel32.dll", CharSet=CharSet.Unicode,SetLastError=true)] public static extern IntPtr BeginUpdateResourceW(string file,bool delete);
[DllImport("kernel32.dll", CharSet=CharSet.Unicode,SetLastError=true)] public static extern bool UpdateResourceW(IntPtr h,IntPtr type,IntPtr id,ushort lang,byte[] data,uint n);
[DllImport("kernel32.dll", CharSet=CharSet.Unicode,SetLastError=true)] public static extern bool EndUpdateResourceW(IntPtr h,bool discard);
}
"@
$file=Join-Path $PSScriptRoot 'L7Tray.exe'
$data=[IO.File]::ReadAllBytes((Join-Path $PSScriptRoot 'L7Air.ico'))
$count=[BitConverter]::ToUInt16($data,4)
$group=[byte[]]::new(6+14*$count)
[Array]::Copy($data,$group,6)
$h=[L7Resources]::BeginUpdateResourceW($file,$false)
if(!$h){throw 'Cannot open executable'}
try{
 for($i=0;$i -lt $count;$i++){
 $a=6+$i*16;$b=6+$i*14
 [Array]::Copy($data,$a,$group,$b,12)
 $group[$b+12]=1+$i
 $n=[BitConverter]::ToInt32($data,$a+8)
 $pos=[BitConverter]::ToInt32($data,$a+12)
 $png=[byte[]]::new($n)
 [Array]::Copy($data,$pos,$png,0,$n)
 if(![L7Resources]::UpdateResourceW($h,3,($i+1),0,$png,$n)){throw 'Icon entry failed'}
 }
 if(![L7Resources]::UpdateResourceW($h,14,101,0,$group,$group.Length)){throw 'Icon group failed'}
} catch{[L7Resources]::EndUpdateResourceW($h,$true);throw}
if(![L7Resources]::EndUpdateResourceW($h,$false)){throw 'Could not save resources'}
