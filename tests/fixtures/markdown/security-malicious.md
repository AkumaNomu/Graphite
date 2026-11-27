# Security Fixture

<script>window.evil = 1;</script>
<iframe srcdoc="<script>alert(1)</script>"></iframe>
<img src="x" onerror="alert(1)" />
<a href="javascript:alert(1)">Raw XSS</a>

[Click XSS](<javascript:alert(1)>)
[Click VBS](<vbscript:msgbox(1)>)
[Custom scheme](customscheme:test)
[Safe link](https://example.com/docs)

![Unsafe data](<data:text/html,\<script\>alert(1)\</script\>>)
![UNC path](//server/share/img.png)
