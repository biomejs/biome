// should not generate diagnostics
<>
  <button className={"tw:px-4 tw:py-2 " + myVar} />
  <button className={myVar + " tw:px-4 tw:py-2"} />
  <button className={before + " p-4 px-2 " + after} />
  <button className={before + " " + after} />
  <button className={"p-4 px-2" + suffix} />
  <button className={`p-4 ${extra} px-2 ` + after} />
  <button className={(saved = "p-4 ") + after} />
  <button className={before + (update(), " px-2")} />
  <button className={saved += " p-4"} />
  <button className={"foo " + suffix} />
</>
