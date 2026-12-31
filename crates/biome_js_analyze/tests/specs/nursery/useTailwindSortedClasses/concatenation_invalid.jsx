// should generate diagnostics
<>
  <button className={" px-2 p-4 " + myVar} />
  <button className={myVar + " px-2 p-4"} />
  <button className={before + " px-2 p-4 " + after} />
  <button className={before + `  px-2 p-4
${after}`} />
</>
